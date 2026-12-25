use std::future::IntoFuture;
use std::net::{SocketAddr, TcpListener};
use std::sync::Arc;
use std::thread;

use axum::body::Body;
use axum::http::{HeaderMap, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use tokio::sync::oneshot;
use tokio_stream::{StreamExt, wrappers::WatchStream};
use tonic::{Request, Response as RpcResponse, Status};
use tower::Layer;

use super::ledger::Command;
use super::proto::operations_server::{Operations, OperationsServer};
use super::recent::Recent;
use super::{Hub, StoreError, proto, store::Store};

const WEB_WORKER_THREADS: usize = 2;
mod console {
    svelterust::routes!();
}
#[derive(Clone)]
pub(crate) struct Service(pub(crate) Hub);

const STORAGE_QUEUE_WAIT: std::time::Duration = std::time::Duration::from_secs(5);
const SLOW_STORAGE_REQUEST_US: u128 = 100_000;

impl Service {
    async fn blocking<T, F>(&self, action: F) -> Result<RpcResponse<T>, Status>
    where
        T: Send + 'static,
        F: FnOnce(&Hub) -> Result<T, StoreError> + Send + 'static,
    {
        let permit = tokio::time::timeout(STORAGE_QUEUE_WAIT, self.0.reads.clone().acquire_owned())
            .await
            .map_err(|_| Status::unavailable("Storage is busy. Retry shortly"))?
            .map_err(|_| Status::internal("Storage request queue closed"))?;
        let hub = self.0.clone();
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            let started = std::time::Instant::now();
            let result = action(&hub).map(RpcResponse::new).map_err(status);
            let elapsed_us = started.elapsed().as_micros();
            if elapsed_us >= SLOW_STORAGE_REQUEST_US {
                log::warn!(
                    "Operations storage stall: response={} elapsed_us={elapsed_us}",
                    std::any::type_name::<T>()
                );
            }
            result
        })
        .await
        .map_err(|_| Status::internal("Storage task failed"))?
    }

    async fn write<T, F>(&self, action: F) -> Result<RpcResponse<T>, Status>
    where
        T: Send + 'static,
        F: FnOnce(&Hub, &mut Store) -> Result<T, StoreError> + Send + 'static,
    {
        self.blocking(move |hub| {
            let mut store = hub.store.lock().map_err(|_| poisoned())?;
            action(hub, &mut store)
        })
        .await
    }

    async fn read<T, F>(&self, action: F) -> Result<RpcResponse<T>, Status>
    where
        T: Send + 'static,
        F: FnOnce(&Store) -> Result<T, StoreError> + Send + 'static,
    {
        self.blocking(move |hub| {
            let store = hub.reader.as_ref().unwrap_or(&hub.store);
            let store = store.lock().map_err(|_| poisoned())?;
            action(&store)
        })
        .await
    }

    async fn read_recent<T, F>(&self, action: F) -> Result<RpcResponse<T>, Status>
    where
        T: Send + 'static,
        F: FnOnce(&Store, &Recent) -> Result<T, StoreError> + Send + 'static,
    {
        self.blocking(move |hub| {
            let store = hub.reader.as_ref().unwrap_or(&hub.store);
            let store = store.lock().map_err(|_| poisoned())?;
            let recent = hub.recent.lock().map_err(|_| poisoned())?;
            action(&store, &recent)
        })
        .await
    }

    async fn recent<T, F>(&self, action: F) -> Result<RpcResponse<T>, Status>
    where
        T: Send + 'static,
        F: FnOnce(&Recent) -> Result<T, StoreError> + Send + 'static,
    {
        self.blocking(move |hub| action(&*hub.recent.lock().map_err(|_| poisoned())?))
            .await
    }

    async fn queue_dispatch(
        &self,
        request: proto::StartDispatchRequest,
    ) -> Result<proto::DispatchCall, Status> {
        Ok(self
            .write(move |hub, store| {
                let (call, new) = store.queue_dispatch(request, &hub.ids)?;
                if new {
                    hub.link.queue_dispatch(call.clone());
                }
                Ok(call)
            })
            .await?
            .into_inner())
    }

    async fn cancel_dispatch(&self, id: i64) -> Result<RpcResponse<proto::DispatchCall>, Status> {
        self.write(move |hub, store| {
            if hub.link.take_dispatch(id).is_some() {
                store.end_queued(proto::RecordKind::Dispatch, id)?;
            } else {
                hub.link.send(Command::CancelDispatch(id));
            }
            store.dispatch_call(id)
        })
        .await
    }

    fn note(&self, component: &str, message: String, phone_id: Option<i64>) {
        self.0
            .push(super::telemetry::Telemetry::Event(proto::Event {
                run_id: (*self.0.run_id).clone(),
                unix_ms: super::unix_ms(),
                level: proto::EventLevel::Info as i32,
                component: component.into(),
                message,
                phone_id,
                ..Default::default()
            }));
    }

    fn subscriber_changed(&self, subscriber: &proto::Subscriber) {
        self.0
            .link
            .send(Command::Subscriber(Box::new(subscriber.clone())));
    }
}

fn poisoned() -> StoreError {
    StoreError::Invalid("Storage lock poisoned")
}

#[tonic::async_trait]
impl Operations for Service {
    async fn get_hub_talkgroups(
        &self,
        _request: Request<proto::Empty>,
    ) -> Result<RpcResponse<proto::HubTalkgroups>, Status> {
        Ok(RpcResponse::new(self.0.hub_ptt.snapshot()))
    }
    async fn configure_hub_talkgroups(
        &self,
        request: Request<proto::HubConnectionRequest>,
    ) -> Result<RpcResponse<proto::HubTalkgroups>, Status> {
        let link = self.0.hub_ptt.clone();
        tokio::task::spawn_blocking(move || {
            link.configure(request.into_inner())
                .map(RpcResponse::new)
                .map_err(status)
        })
        .await
        .map_err(|_| Status::internal("Hub settings task failed"))?
    }
    async fn set_hub_talkgroup_mapping(
        &self,
        request: Request<proto::HubMapping>,
    ) -> Result<RpcResponse<proto::HubTalkgroups>, Status> {
        let link = self.0.hub_ptt.clone();
        tokio::task::spawn_blocking(move || {
            link.set_mapping(request.into_inner())
                .map(RpcResponse::new)
                .map_err(status)
        })
        .await
        .map_err(|_| Status::internal("Hub mapping task failed"))?
    }

    type ListenDispatchStream = std::pin::Pin<
        Box<dyn tokio_stream::Stream<Item = Result<proto::DispatchAudioChunk, Status>> + Send>,
    >;

    async fn listen_dispatch(
        &self,
        request: Request<proto::ListenDispatchRequest>,
    ) -> Result<RpcResponse<Self::ListenDispatchStream>, Status> {
        Ok(RpcResponse::new(Box::pin(
            self.0.dispatch_listen.subscribe(request.into_inner())?,
        )))
    }

    async fn start_dispatch(
        &self,
        request: Request<proto::StartDispatchRequest>,
    ) -> Result<RpcResponse<proto::DispatchCall>, Status> {
        Ok(RpcResponse::new(
            self.queue_dispatch(request.into_inner()).await?,
        ))
    }

    async fn begin_dispatch_speech(
        &self,
        request: Request<proto::StartDispatchRequest>,
    ) -> Result<RpcResponse<proto::DispatchCall>, Status> {
        if self
            .0
            .counters
            .lifecycle
            .load(std::sync::atomic::Ordering::Relaxed)
            != proto::Lifecycle::Running as u32
        {
            return Err(Status::failed_precondition(
                "Start the cell before speaking to a talkgroup",
            ));
        }
        let call = self.queue_dispatch(request.into_inner()).await?;
        if !matches!(
            proto::DispatchState::try_from(call.state),
            Ok(proto::DispatchState::Queued | proto::DispatchState::Paging)
        ) {
            return Err(Status::failed_precondition(
                "Dispatch has already started or ended",
            ));
        }
        if let Err(error) = self.0.dispatch_audio.open(call.id, call.duration_ms) {
            self.cancel_dispatch(call.id).await?;
            return Err(error);
        }
        Ok(RpcResponse::new(call))
    }

    async fn push_dispatch_audio(
        &self,
        request: Request<proto::DispatchAudioRequest>,
    ) -> Result<RpcResponse<proto::Empty>, Status> {
        if self
            .0
            .counters
            .lifecycle
            .load(std::sync::atomic::Ordering::Relaxed)
            != proto::Lifecycle::Running as u32
        {
            return Err(Status::failed_precondition("Cell is not running"));
        }
        let request = request.into_inner();
        let id = request.dispatch_id;
        let call = self
            .read(move |store| store.dispatch_call(id))
            .await?
            .into_inner();
        if call.state != proto::DispatchState::Granted as i32
            || call.cancellation_requested
            || call.current_talker_id != Some(call.talker_id)
        {
            return Err(Status::failed_precondition(
                "Microphone audio requires the active network talker grant",
            ));
        }
        let rate = call
            .channel_identifier
            .and_then(|id| u8::try_from(id).ok())
            .and_then(|id| dimrs_l2::ChannelIdTable::UsIden.decode(id))
            .and_then(|channel| crate::VoiceCodec::from_interleave(channel.interleave))
            .ok_or_else(|| Status::failed_precondition("Unsupported dispatch voice channel"))?;
        let audio = self.0.dispatch_audio.clone();
        tokio::task::spawn_blocking(move || {
            audio.push(id, request.sequence, &request.pcm_s16le, rate)
        })
        .await
        .map_err(|_| Status::internal("Microphone encoding task failed"))??;
        Ok(RpcResponse::new(proto::Empty {}))
    }

    async fn end_dispatch(
        &self,
        request: Request<proto::RecordId>,
    ) -> Result<RpcResponse<proto::DispatchCall>, Status> {
        let id = request.into_inner().id;
        self.0.dispatch_audio.close(id);
        self.cancel_dispatch(id).await
    }

    async fn get_capture_usage(
        &self,
        _: Request<proto::Empty>,
    ) -> Result<RpcResponse<proto::CaptureUsage>, Status> {
        let yaml = self.0.snapshot().configuration_yaml;
        let path = self.0.configuration_path.clone();
        let usage = tokio::task::spawn_blocking(move || {
            let config = crate::BtsConfig::parse(&yaml, &path)
                .map_err(|error| StoreError::Configuration(error.to_string()))?;
            let mut usage = proto::CaptureUsage {
                max_bytes: config.capture.max_bytes,
                max_files: config.capture.max_files as u64,
                directory: config.capture.dir.display().to_string(),
                unix_ms: super::unix_ms(),
                ..Default::default()
            };
            let entries = match std::fs::read_dir(&config.capture.dir) {
                Ok(entries) => entries,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(usage),
                Err(error) => return Err(StoreError::Io(error)),
            };
            for entry in entries {
                let metadata = std::fs::symlink_metadata(entry?.path())?;
                if metadata.is_file() {
                    usage.used_bytes = usage.used_bytes.saturating_add(metadata.len());
                    usage.used_files = usage.used_files.saturating_add(1);
                }
            }
            Ok::<_, StoreError>(usage)
        })
        .await
        .map_err(|_| Status::internal("Capture usage task failed"))?
        .map_err(status)?;
        Ok(RpcResponse::new(usage))
    }
    async fn get_record(
        &self,
        request: Request<proto::RecordRequest>,
    ) -> Result<RpcResponse<proto::RecordDetail>, Status> {
        let request = request.into_inner();
        self.read_recent(move |store, recent| store.record_detail(&request, recent))
            .await
    }
    async fn list_records(
        &self,
        request: Request<proto::RecordQuery>,
    ) -> Result<RpcResponse<proto::RecordPage>, Status> {
        let request = request.into_inner();
        self.read_recent(move |store, recent| store.records(&request, recent))
            .await
    }
    async fn get_dispatch(
        &self,
        request: Request<proto::RecordId>,
    ) -> Result<RpcResponse<proto::DispatchCall>, Status> {
        let id = request.into_inner().id;
        self.read(move |store| store.dispatch_call(id)).await
    }

    async fn list_dispatch(
        &self,
        _: Request<proto::Empty>,
    ) -> Result<RpcResponse<proto::DispatchCallList>, Status> {
        self.read(|store| {
            Ok(proto::DispatchCallList {
                calls: store.dispatch_calls()?,
            })
        })
        .await
    }

    async fn start_call(
        &self,
        request: Request<proto::StartCallRequest>,
    ) -> Result<RpcResponse<proto::CallRecord>, Status> {
        let request = request.into_inner();
        self.write(move |hub, store| {
            let (call, new) = store.queue_call(request, &hub.ids)?;
            if new {
                hub.link.queue_call(call.clone());
            }
            Ok(call)
        })
        .await
    }
    async fn end_call(
        &self,
        request: Request<proto::RecordId>,
    ) -> Result<RpcResponse<proto::CallRecord>, Status> {
        let id = request.into_inner().id;
        self.write(move |hub, store| {
            if hub.link.take_call(id).is_some() {
                store.end_queued(proto::RecordKind::Call, id)?;
            } else {
                hub.link.send(Command::CancelCall(id));
            }
            store.call(id)
        })
        .await
    }
    async fn list_calls(
        &self,
        _: Request<proto::Empty>,
    ) -> Result<RpcResponse<proto::CallList>, Status> {
        self.read(|store| {
            Ok(proto::CallList {
                calls: store.calls()?,
            })
        })
        .await
    }
    async fn send_sms(
        &self,
        request: Request<proto::SendSmsRequest>,
    ) -> Result<RpcResponse<proto::SmsMessage>, Status> {
        let request = request.into_inner();
        self.write(move |_, store| store.queue_sms(request)).await
    }
    async fn list_sms(
        &self,
        _: Request<proto::Empty>,
    ) -> Result<RpcResponse<proto::SmsList>, Status> {
        self.read(|store| {
            Ok(proto::SmsList {
                messages: store.sms_messages()?,
                incoming: store.incoming_sms_messages()?,
            })
        })
        .await
    }
    async fn get_snapshot(
        &self,
        _: Request<proto::Empty>,
    ) -> Result<RpcResponse<proto::Snapshot>, Status> {
        Ok(RpcResponse::new(self.0.snapshot()))
    }
    type WatchStream =
        std::pin::Pin<Box<dyn tokio_stream::Stream<Item = Result<proto::Snapshot, Status>> + Send>>;
    async fn watch(
        &self,
        _: Request<proto::Empty>,
    ) -> Result<RpcResponse<Self::WatchStream>, Status> {
        Ok(RpcResponse::new(Box::pin(
            WatchStream::new(self.0.snapshots.subscribe()).map(|s| Ok((*s).clone())),
        )))
    }
    async fn list_subscribers(
        &self,
        request: Request<proto::DirectoryQuery>,
    ) -> Result<RpcResponse<proto::SubscriberList>, Status> {
        let query = request.into_inner();
        self.read(move |s| s.subscriber_page(&query)).await
    }
    async fn create_subscriber(
        &self,
        request: Request<proto::SubscriberWrite>,
    ) -> Result<RpcResponse<proto::Subscriber>, Status> {
        let record = request.into_inner();
        if record.id != 0 {
            return Err(Status::invalid_argument("Create requires a zero record ID"));
        }
        let subscriber = self.write(move |_, s| s.write_subscriber(record)).await?;
        self.subscriber_changed(subscriber.get_ref());
        self.note(
            "subscribers",
            format!("Subscriber {} created", subscriber.get_ref().id),
            None,
        );
        Ok(subscriber)
    }
    async fn update_subscriber(
        &self,
        request: Request<proto::SubscriberWrite>,
    ) -> Result<RpcResponse<proto::Subscriber>, Status> {
        let record = request.into_inner();
        if record.id <= 0 || record.expected_revision == 0 {
            return Err(Status::invalid_argument(
                "Update requires record ID and current revision",
            ));
        }
        let subscriber = self.write(move |_, s| s.write_subscriber(record)).await?;
        self.subscriber_changed(subscriber.get_ref());
        self.note(
            "subscribers",
            format!("Subscriber {} updated", subscriber.get_ref().id),
            None,
        );
        Ok(subscriber)
    }
    async fn delete_subscriber(
        &self,
        request: Request<proto::DeleteSubscriberRequest>,
    ) -> Result<RpcResponse<proto::Empty>, Status> {
        let r = request.into_inner();
        let subscriber = self
            .write(move |_, s| s.delete_subscriber(r.id, r.expected_revision))
            .await?;
        self.subscriber_changed(subscriber.get_ref());
        self.note(
            "subscribers",
            format!(
                "Subscriber {} removed. Historical associations retained.",
                subscriber.get_ref().id
            ),
            None,
        );
        Ok(RpcResponse::new(proto::Empty {}))
    }
    async fn list_phones(
        &self,
        request: Request<proto::DirectoryQuery>,
    ) -> Result<RpcResponse<proto::PhoneList>, Status> {
        let query = request.into_inner();
        let cell = self.0.snapshots.borrow().clone();
        self.read_recent(move |s, recent| s.phone_page(&query, &cell, recent))
            .await
    }
    async fn get_phone(
        &self,
        request: Request<proto::RecordId>,
    ) -> Result<RpcResponse<proto::Phone>, Status> {
        let id = request.into_inner().id;
        self.read_recent(move |s, recent| s.phone(id, recent)).await
    }
    async fn list_registrations(
        &self,
        _: Request<proto::Empty>,
    ) -> Result<RpcResponse<proto::RegistrationList>, Status> {
        self.read(|s| {
            Ok(proto::RegistrationList {
                registrations: s.registrations()?,
            })
        })
        .await
    }
    async fn link_phone(
        &self,
        request: Request<proto::LinkPhoneRequest>,
    ) -> Result<RpcResponse<proto::Phone>, Status> {
        let r = request.into_inner();
        let phone = self
            .write(move |hub, s| {
                let recent = hub.recent.lock().map_err(|_| poisoned())?;
                s.link_phone(r.phone_id, r.subscriber_id, &recent)
            })
            .await?;
        self.note(
            "phones",
            format!(
                "Phone {} subscriber association changed to {:?}",
                r.phone_id, r.subscriber_id
            ),
            Some(r.phone_id),
        );
        Ok(phone)
    }
    async fn list_messages(
        &self,
        request: Request<proto::MessageQuery>,
    ) -> Result<RpcResponse<proto::MessagePage>, Status> {
        let r = request.into_inner();
        self.recent(move |recent| recent.messages(&r)).await
    }
    async fn get_message(
        &self,
        request: Request<proto::RecordId>,
    ) -> Result<RpcResponse<proto::L3Message>, Status> {
        let r = request.into_inner();
        self.recent(move |recent| recent.message(r.id)).await
    }
    async fn list_events(
        &self,
        request: Request<proto::EventQuery>,
    ) -> Result<RpcResponse<proto::EventPage>, Status> {
        let r = request.into_inner();
        self.recent(move |recent| recent.events(&r)).await
    }
    async fn list_captures(
        &self,
        _: Request<proto::Empty>,
    ) -> Result<RpcResponse<proto::CaptureList>, Status> {
        let mut list = self
            .recent(|recent| {
                Ok(proto::CaptureList {
                    captures: recent.captures().cloned().collect(),
                })
            })
            .await?
            .into_inner();
        list = tokio::task::spawn_blocking(move || {
            super::store::refresh_capture_files(&mut list.captures);
            list
        })
        .await
        .map_err(|_| Status::internal("Capture file check failed"))?;
        Ok(RpcResponse::new(list))
    }
    async fn control(
        &self,
        request: Request<proto::ControlRequest>,
    ) -> Result<RpcResponse<proto::CommandResult>, Status> {
        let action = proto::ControlAction::try_from(request.into_inner().action)
            .map_err(|_| Status::invalid_argument("Unknown control action"))?;
        if action == proto::ControlAction::Unspecified {
            return Err(Status::invalid_argument("Start or stop is required"));
        }
        let lifecycle = self
            .0
            .counters
            .lifecycle
            .load(std::sync::atomic::Ordering::Relaxed);
        let can_start = matches!(
            proto::Lifecycle::try_from(lifecycle as i32),
            Ok(proto::Lifecycle::Stopped | proto::Lifecycle::Faulted)
        );
        if (action == proto::ControlAction::Start && !can_start)
            || (action == proto::ControlAction::Stop && can_start)
        {
            return Err(Status::failed_precondition(
                "Requested action does not match the cell lifecycle",
            ));
        }
        self.0.commands.try_send(action).map_err(|e| match e {
            std::sync::mpsc::TrySendError::Full(_) => {
                Status::resource_exhausted("Control queue full")
            }
            std::sync::mpsc::TrySendError::Disconnected(_) => {
                Status::unavailable("Runtime supervisor stopped")
            }
        })?;
        Ok(RpcResponse::new(proto::CommandResult {
            message: "Command accepted. Watch lifecycle for the completed transition.".into(),
        }))
    }
}
fn status(error: StoreError) -> Status {
    match error {
        StoreError::Invalid(message) => Status::invalid_argument(message),
        StoreError::Configuration(message) => Status::invalid_argument(message),
        StoreError::NotFound => Status::not_found(error.to_string()),
        StoreError::Conflict => Status::aborted(error.to_string()),
        StoreError::Sql(rusqlite::Error::SqliteFailure(ref failure, _))
            if matches!(
                failure.code,
                rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked
            ) =>
        {
            Status::unavailable("Storage is busy. Retry shortly")
        }
        _ => {
            log::error!("operations storage: {error}");
            Status::internal("Storage operation failed")
        }
    }
}
async fn asset(uri: Uri, hub: Hub) -> Response {
    if let Some(record) = uri.path().strip_prefix("/captures/") {
        let (record, download) = record.split_once('/').unwrap_or((record, "wav"));
        if !matches!(download, "wav" | "metadata") {
            return StatusCode::NOT_FOUND.into_response();
        }
        let Ok(id) = record.parse::<i64>() else {
            return StatusCode::NOT_FOUND.into_response();
        };
        let recent = hub.recent.clone();
        let captured = tokio::task::spawn_blocking(move || {
            recent
                .lock()
                .map_err(|_| StoreError::Invalid("storage lock poisoned"))?
                .capture(id)
        })
        .await;
        let capture = match captured {
            Ok(Ok(capture)) => capture,
            _ => return StatusCode::NOT_FOUND.into_response(),
        };
        if download == "metadata" {
            return (
                [
                    (header::CONTENT_TYPE, "application/json"),
                    (header::CONTENT_DISPOSITION, "attachment"),
                    (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
                ],
                Body::from(capture.metadata_json),
            )
                .into_response();
        }
        let file = match tokio::fs::File::open(&capture.path).await {
            Ok(file) => file,
            Err(_) => return StatusCode::NOT_FOUND.into_response(),
        };
        return (
            [
                (header::CONTENT_TYPE, "audio/wav"),
                (header::CONTENT_DISPOSITION, "attachment"),
                (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            ],
            Body::from_stream(tokio_util::io::ReaderStream::new(file)),
        )
            .into_response();
    }
    StatusCode::NOT_FOUND.into_response()
}
fn origin_allowed(headers: &HeaderMap, allowed: &[String]) -> bool {
    let Some(origin) = headers.get(header::ORIGIN) else {
        return true;
    };
    let Some(host) = headers.get(header::HOST).and_then(|v| v.to_str().ok()) else {
        return false;
    };
    let Ok(origin) = origin.to_str() else {
        return false;
    };
    if allowed.iter().any(|allowed| origin == allowed) {
        return true;
    }
    origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"))
        .is_some_and(|authority| authority == host)
}
async fn same_origin(
    axum::extract::State(allowed): axum::extract::State<Arc<Vec<String>>>,
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    if !origin_allowed(request.headers(), &allowed) {
        return StatusCode::FORBIDDEN.into_response();
    }
    next.run(request).await
}

pub struct Server {
    stop: Option<oneshot::Sender<()>>,
    thread: Option<thread::JoinHandle<Result<(), std::io::Error>>>,
    address: SocketAddr,
}
impl Server {
    pub fn codegen(root: &std::path::Path) -> std::io::Result<()> {
        svelterust::App::new(console::bindings(), svelterust::assets!("../../ui/build/"))
            .codegen(root)?;
        Ok(())
    }

    pub fn start(address: SocketAddr, hub: Hub) -> Result<Self, std::io::Error> {
        Self::start_with_origins(address, hub, Vec::new())
    }
    pub fn start_with_origins(
        address: SocketAddr,
        hub: Hub,
        allowed_origins: Vec<String>,
    ) -> Result<Self, std::io::Error> {
        for origin in &allowed_origins {
            let valid = origin.parse::<Uri>().is_ok_and(|uri| {
                matches!(uri.scheme_str(), Some("http" | "https"))
                    && uri.authority().is_some()
                    && uri.path() == "/"
                    && uri.query().is_none()
            }) && !origin.contains(['@', '#'])
                && !origin.ends_with('/');
            if !valid {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "Web origin must be an HTTP(S) origin without a path",
                ));
            }
        }
        let allowed_origins = Arc::new(allowed_origins);
        let listener = TcpListener::bind(address)?;
        listener.set_nonblocking(true)?;
        let address = listener.local_addr()?;
        let (stop, stopped) = oneshot::channel();
        let (ready, started) = std::sync::mpsc::sync_channel(1);
        let thread = thread::Builder::new()
            .name("iden-web".into())
            .spawn(move || {
                let runtime = tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(WEB_WORKER_THREADS)
                    .enable_all()
                    .build()?;
                runtime.block_on(async move {
                    let service = tonic_web::GrpcWebLayer::new()
                        .layer(OperationsServer::new(Service(hub.clone())));
                    let console = svelterust::App::new(
                        console::bindings(),
                        svelterust::assets!("../../ui/build/"),
                    )
                    .state(Service(hub.clone()))
                    // Every request reaches the outer origin guard, including socket upgrades.
                    .check_origin(false)
                    .start()
                    .await
                    .map_err(std::io::Error::other)?;
                    let router = tonic::service::Routes::new(service)
                        .into_axum_router()
                        .route(
                            "/captures/{record}",
                            axum::routing::get({
                                let hub = hub.clone();
                                move |uri: Uri| asset(uri, hub.clone())
                            }),
                        )
                        .route(
                            "/captures/{record}/{download}",
                            axum::routing::get(move |uri: Uri| asset(uri, hub.clone())),
                        )
                        .fallback_service(console.router())
                        .layer(axum::middleware::from_fn_with_state(
                            allowed_origins,
                            same_origin,
                        ));
                    let serve = axum::serve(tokio::net::TcpListener::from_std(listener)?, router)
                        .into_future();
                    let _ = ready.send(());
                    let result = tokio::select! {result=serve=>result,_=stopped=>Ok(())};
                    console.shutdown().await;
                    result
                })
            })?;
        if started.recv().is_err() {
            thread
                .join()
                .map_err(|_| std::io::Error::other("Web server panicked"))??;
            return Err(std::io::Error::other("Web server stopped during startup"));
        }
        Ok(Self {
            stop: Some(stop),
            thread: Some(thread),
            address,
        })
    }
    pub fn address(&self) -> SocketAddr {
        self.address
    }
    pub fn stop(mut self) -> Result<(), std::io::Error> {
        self.request_stop();
        if let Some(thread) = self.thread.take() {
            thread
                .join()
                .map_err(|_| std::io::Error::other("Web server panicked"))??;
        }
        Ok(())
    }
    fn request_stop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        self.request_stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::path::Path;

    fn http(address: SocketAddr, request: &[u8]) -> String {
        let mut socket = TcpStream::connect(address).unwrap();
        socket
            .set_read_timeout(Some(std::time::Duration::from_secs(3)))
            .unwrap();
        socket.write_all(request).unwrap();
        let mut bytes = Vec::new();
        socket.read_to_end(&mut bytes).unwrap();
        String::from_utf8_lossy(&bytes).into_owned()
    }
    #[tokio::test]
    async fn talkgroup_audio_streams_pcm_over_the_management_service() {
        let yaml = include_str!("../../tests/data/bts.example.yaml");
        let config = crate::BtsConfig::parse(yaml, Path::new("bts.example.yaml")).unwrap();
        let (hub, _, journal) = Hub::new(
            Path::new(":memory:"),
            &config,
            yaml.into(),
            "bts.example.yaml".into(),
        )
        .unwrap();
        let server = Server::start("127.0.0.1:0".parse().unwrap(), hub.clone()).unwrap();
        let mut client = proto::operations_client::OperationsClient::connect(format!(
            "http://{}",
            server.address()
        ))
        .await
        .unwrap();
        let mut stream = client
            .listen_dispatch(proto::ListenDispatchRequest {
                network: "316-1".into(),
                group_id: 1,
            })
            .await
            .unwrap()
            .into_inner();
        assert!(
            stream
                .message()
                .await
                .unwrap()
                .unwrap()
                .pcm_s16le
                .is_empty()
        );
        let frames = [dimrs_coding::speech::PrioritizedSpeechFrame::idle(); 2];
        hub.dispatch_listen.publish(
            "316-1",
            1,
            2,
            "run",
            1,
            crate::voice::SpeechBurst {
                ntu: crate::traffic::speech_ntu(&frames),
                rate: crate::VoiceCodec::Vselp8000,
            },
        );
        let chunk = tokio::time::timeout(std::time::Duration::from_secs(1), stream.message())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert_eq!(
            chunk.pcm_s16le.len(),
            dimrs_vocoder::FRAME_SAMPLES * dimrs_coding::speech::FRAMES_PER_UNIT * size_of::<i16>()
        );
        assert_eq!((chunk.talker_id, chunk.dispatch_id), (2, 1));
        drop(stream);
        drop(client);
        server.stop().unwrap();
        journal.finish();
    }

    fn wait_for(mut done: impl FnMut() -> bool) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !done() {
            assert!(
                std::time::Instant::now() < deadline,
                "operations thread stalled"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    #[tokio::test]
    async fn microphone_rpc_requires_running_cell_current_grant_and_open_session() {
        let config = crate::operations::ledger::tests::config();
        let (hub, _, journal) = Hub::new(
            Path::new(":memory:"),
            &config,
            include_str!("../../tests/data/bts.example.yaml").into(),
            "bts.example.yaml".into(),
        )
        .unwrap();
        let mut ledger = hub.take_ledger(&config).unwrap();
        let mut member = crate::operations::ledger::tests::admitted(
            &mut ledger,
            &config,
            dimrs_l3::registration::MobileIdentity::Imsi("316010123450001".into()),
        );
        member.group_ids = vec![1];
        member.service = proto::RegistrationService::Dispatch as i32;
        member.state = proto::RegistrationState::Registered as i32;
        ledger.registration(&member).unwrap();
        wait_for(|| {
            !hub.store
                .lock()
                .unwrap()
                .dispatch_members(&member.network, 1)
                .unwrap()
                .is_empty()
        });
        let request = proto::StartDispatchRequest {
            network: member.network.clone(),
            group_id: 1,
            talker_id: 2,
            duration_ms: 1000,
            request_id: "rpc-microphone".into(),
        };
        let service = Service(hub.clone());
        assert_eq!(
            service
                .begin_dispatch_speech(Request::new(request.clone()))
                .await
                .unwrap_err()
                .code(),
            tonic::Code::FailedPrecondition
        );
        hub.counters.lifecycle.store(
            proto::Lifecycle::Running as u32,
            std::sync::atomic::Ordering::Relaxed,
        );
        let call = service
            .begin_dispatch_speech(Request::new(request))
            .await
            .unwrap()
            .into_inner();
        let audio = proto::DispatchAudioRequest {
            dispatch_id: call.id,
            sequence: 0,
            pcm_s16le: vec![0; 1440],
        };
        assert_eq!(
            service
                .push_dispatch_audio(Request::new(audio.clone()))
                .await
                .unwrap_err()
                .code(),
            tonic::Code::FailedPrecondition
        );
        let applied = |channel: u32| {
            wait_for(|| {
                hub.store
                    .lock()
                    .unwrap()
                    .dispatch_call(call.id)
                    .unwrap()
                    .channel_identifier
                    == Some(channel)
            })
        };
        ledger.sync();
        let mut granted = ledger
            .claim_dispatch(&call.network, &hub.run_id, 1)
            .unwrap()
            .remove(0);
        granted.state = proto::DispatchState::Granted as i32;
        granted.current_talker_id = Some(granted.talker_id);
        granted.channel_identifier = Some(0x1A);
        let mut granted = ledger.update_dispatch(&granted, &hub.run_id).unwrap();
        granted.channel_identifier = Some(0x61);
        let mut granted = ledger.update_dispatch(&granted, &hub.run_id).unwrap();
        applied(0x61);
        assert_eq!(
            service
                .push_dispatch_audio(Request::new(audio.clone()))
                .await
                .unwrap_err()
                .code(),
            tonic::Code::FailedPrecondition
        );
        granted.channel_identifier = Some(0x1A);
        ledger.update_dispatch(&granted, &hub.run_id).unwrap();
        applied(0x1A);
        service
            .push_dispatch_audio(Request::new(audio.clone()))
            .await
            .unwrap();
        assert_eq!(hub.dispatch_audio.drain(call.id).len(), 2);
        service
            .end_dispatch(Request::new(proto::RecordId { id: call.id }))
            .await
            .unwrap();
        ledger.sync();
        wait_for(|| {
            hub.store
                .lock()
                .unwrap()
                .dispatch_call(call.id)
                .unwrap()
                .cancellation_requested
        });
        assert_eq!(
            service
                .push_dispatch_audio(Request::new(audio))
                .await
                .unwrap_err()
                .code(),
            tonic::Code::FailedPrecondition
        );
        ledger.close();
        drop(journal);
    }

    #[test]
    fn configured_origin_allows_proxy_rewritten_host_without_trusting_forwarded_headers() {
        let yaml = include_str!("../../tests/data/bts.example.yaml");
        let config = crate::BtsConfig::parse(yaml, Path::new("bts.example.yaml")).unwrap();
        let (hub, _, journal) = Hub::new(
            Path::new(":memory:"),
            &config,
            yaml.into(),
            "bts.example.yaml".into(),
        )
        .unwrap();
        assert!(
            Server::start_with_origins(
                "127.0.0.1:0".parse().unwrap(),
                hub.clone(),
                vec!["null".into()]
            )
            .is_err()
        );
        assert!(
            Server::start_with_origins(
                "127.0.0.1:0".parse().unwrap(),
                hub.clone(),
                vec!["http://localhost/path".into()]
            )
            .is_err()
        );
        let server = Server::start_with_origins(
            "127.0.0.1:0".parse().unwrap(),
            hub,
            vec!["http://localhost:8088".into()],
        )
        .unwrap();
        let allowed = http(server.address(), b"GET / HTTP/1.1\r\nHost: 127.0.0.1:8082\r\nOrigin: http://localhost:8088\r\nConnection: close\r\n\r\n");
        assert!(allowed.starts_with("HTTP/1.1 200"));
        let denied = http(server.address(), b"GET / HTTP/1.1\r\nHost: 127.0.0.1:8082\r\nOrigin: http://localhost:8089\r\nX-Forwarded-Host: localhost:8089\r\nConnection: close\r\n\r\n");
        assert!(denied.starts_with("HTTP/1.1 403"));
        server.stop().unwrap();
        journal.finish();
    }

    #[test]
    fn embedded_assets_native_grpc_and_browser_origin_guard_share_one_listener() {
        let yaml = include_str!("../../tests/data/bts.example.yaml");
        let config = crate::BtsConfig::parse(yaml, Path::new("bts.example.yaml")).unwrap();
        let (hub, _, journal) = Hub::new(
            Path::new(":memory:"),
            &config,
            yaml.into(),
            "bts.example.yaml".into(),
        )
        .unwrap();
        let server = Server::start("127.0.0.1:0".parse().unwrap(), hub).unwrap();
        let address = server.address();
        let page = http(
            address,
            b"GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        );
        assert!(page.starts_with("HTTP/1.1 200"));
        assert!(page.contains("_app/"));
        let denied=http(address,b"POST /iden.operations.v1.Operations/GetSnapshot HTTP/1.1\r\nHost: localhost\r\nOrigin: null\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        assert!(denied.starts_with("HTTP/1.1 403"));
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.block_on(async {
            let mut client =
                proto::operations_client::OperationsClient::connect(format!("http://{address}"))
                    .await
                    .unwrap();
            let initial = client
                .get_snapshot(proto::Empty {})
                .await
                .unwrap()
                .into_inner();
            assert_eq!(initial.lifecycle, proto::Lifecycle::Stopped as i32);
            let mut record = proto::SubscriberWrite {
                name: "RPC handset".into(),
                identity_kind: proto::IdentityKind::Imsi as i32,
                identity: "316010123450001".into(),
                phone_number: "1001".into(),
                enabled: true,
                ..Default::default()
            };
            let saved = client
                .create_subscriber(record.clone())
                .await
                .unwrap()
                .into_inner();
            assert_eq!(saved.phone_number, "1001");
            record.phone_number = "+12025550123".into();
            record.id = saved.id;
            record.expected_revision = saved.revision;
            record.name = "Edited over gRPC".into();
            let updated = client
                .update_subscriber(record.clone())
                .await
                .unwrap()
                .into_inner();
            assert_eq!(updated.revision, 2);
            assert_eq!(updated.phone_number, "+12025550123");
            assert_eq!(
                client.update_subscriber(record).await.unwrap_err().code(),
                tonic::Code::Aborted
            );
            client
                .delete_subscriber(proto::DeleteSubscriberRequest {
                    id: updated.id,
                    expected_revision: updated.revision,
                })
                .await
                .unwrap();
            assert!(
                client
                    .list_subscribers(proto::DirectoryQuery::default())
                    .await
                    .unwrap()
                    .into_inner()
                    .subscribers
                    .is_empty()
            );
            assert_eq!(
                client
                    .list_messages(proto::MessageQuery {
                        limit: 1000,
                        ..Default::default()
                    })
                    .await
                    .unwrap_err()
                    .code(),
                tonic::Code::InvalidArgument
            );
        });
        server.stop().unwrap();
        journal.finish();
    }
}
