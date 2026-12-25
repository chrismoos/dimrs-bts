use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;

use serde::Deserialize;
use smpp_core::tcp::{Connector, Endpoint};
use smpp_core::{Action, CommandStatus, Connection, ConnectionOptions, State};
use tokio::net::TcpStream;

use crate::operations::{Hub, store::StoreError};

const SMPP_PORT: u16 = 2775;
const SYSTEM_ID_MAX: usize = 15;
const PASSWORD_MAX: usize = 8;
const POLL_INTERVAL: Duration = Duration::from_millis(200);
const IO_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BindRole {
    #[default]
    Server,
    Client,
}

#[derive(Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SmsHubConfig {
    pub enabled: bool,
    pub role: BindRole,
    pub listen_addr: SocketAddr,
    pub hub_addr: SocketAddr,
    pub system_id: String,
    pub password: String,
}

impl Default for SmsHubConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            role: BindRole::Server,
            listen_addr: SocketAddr::from(([127, 0, 0, 1], SMPP_PORT)),
            hub_addr: SocketAddr::from(([100, 71, 0, 1], SMPP_PORT)),
            system_id: String::new(),
            password: String::new(),
        }
    }
}

impl std::fmt::Debug for SmsHubConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SmsHubConfig")
            .field("enabled", &self.enabled)
            .field("role", &self.role)
            .field("listen_addr", &self.listen_addr)
            .field("hub_addr", &self.hub_addr)
            .field("system_id", &self.system_id)
            .field("password", &"<redacted>")
            .finish()
    }
}

impl SmsHubConfig {
    pub fn validate(&self) -> Result<(), &'static str> {
        if !self.enabled {
            return Ok(());
        }
        if self.system_id.is_empty()
            || self.system_id.len() > SYSTEM_ID_MAX
            || !self.system_id.bytes().all(|b| b.is_ascii_graphic())
        {
            return Err("system_id must contain 1 to 15 printable ASCII characters");
        }
        if self.password.is_empty()
            || self.password.len() > PASSWORD_MAX
            || !self.password.bytes().all(|b| b.is_ascii_graphic())
        {
            return Err("password must contain 1 to 8 printable ASCII characters");
        }
        if self.listen_addr.port() == 0 || self.hub_addr.port() == 0 {
            return Err("SMPP addresses require a nonzero TCP port");
        }
        Ok(())
    }
}

pub(crate) fn start(
    hub: Hub,
    config: SmsHubConfig,
    network: String,
    stop: Arc<AtomicBool>,
) -> std::io::Result<Option<std::thread::JoinHandle<()>>> {
    if !config.enabled {
        return Ok(None);
    }
    std::thread::Builder::new()
        .name("iden-smpp".into())
        .spawn(move || {
            match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime.block_on(run(hub, config, network, stop)),
                Err(error) => log::error!("SMS hub runtime failed: {error}"),
            }
        })
        .map(Some)
}

async fn run(hub: Hub, config: SmsHubConfig, network: String, stop: Arc<AtomicBool>) {
    let endpoint = match config.role {
        BindRole::Client => Endpoint::Client(config.hub_addr),
        BindRole::Server => Endpoint::Server(config.listen_addr),
    };
    let mut connector = Connector::new(endpoint);
    while !stop.load(Ordering::Acquire) {
        let result = async {
            let Some(stream) = connector.next(|| stop.load(Ordering::Acquire)).await? else {
                return Ok(());
            };
            connection(&hub, &config, &network, stream, &stop).await
        }
        .await;
        if let Err(error) = result {
            log::warn!("SMS hub disconnected: {error}");
        }
    }
}

async fn connection(
    hub: &Hub,
    config: &SmsHubConfig,
    network: &str,
    stream: TcpStream,
    stop: &AtomicBool,
) -> std::io::Result<()> {
    let mut session = Connection::new(
        stream,
        if config.role == BindRole::Server {
            smpp_core::Config::smsc(&config.system_id)
        } else {
            smpp_core::Config::esme(&config.system_id, &config.password)
        },
        ConnectionOptions {
            bind_timeout: IO_TIMEOUT,
            ..Default::default()
        },
    );
    let mut pending = HashMap::new();
    let mut interval = tokio::time::interval(POLL_INTERVAL);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    hub.store
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .recover_hub_sms(network)
        .map_err(std::io::Error::other)?;
    let result = async {
        loop {
            let action = tokio::select! {
                result = session.next() => match result? {
                    Some(action) => Some(action),
                    None => return Ok(()),
                },
                _ = interval.tick() => None,
            };
            if let Some(action) = action {
                match action {
                    Action::Send(pdu) => session.send(pdu).await?,
                    Action::BindRequest {
                        sequence,
                        system_id,
                        password,
                    } => {
                        let valid = equal_secret(system_id.as_bytes(), config.system_id.as_bytes())
                            & equal_secret(password.as_bytes(), config.password.as_bytes());
                        if valid {
                            session.accept_bind(sequence, system_id).await?;
                        } else {
                            session
                                .reject_bind(sequence, CommandStatus::InvalidPassword)
                                .await?;
                        }
                        if !valid {
                            return Err(std::io::Error::new(
                                std::io::ErrorKind::PermissionDenied,
                                "SMPP credentials rejected",
                            ));
                        }
                        log::info!("SMS hub bound: role=SMSC");
                    }
                    Action::Bound { .. } => log::info!("SMS hub bound: role=ESME"),
                    Action::Message { sequence, body } => {
                        let outcome = hub
                            .store
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .receive_hub_sms(network, &config.system_id, &body);
                        let (status, id) = match outcome {
                            Ok(id) => (CommandStatus::Ok, id),
                            Err(StoreError::Invalid(detail)) => {
                                log::warn!("SMS hub rejected message: {detail}");
                                (CommandStatus::InvalidDestAddress, String::new())
                            }
                            Err(error) => {
                                log::warn!("SMS hub persistence failed: {error}");
                                (CommandStatus::SystemError, String::new())
                            }
                        };
                        session
                            .send(session.respond_to_message(sequence, status, id))
                            .await?;
                    }
                    Action::MessageAck {
                        sequence,
                        status,
                        message_id,
                    } => {
                        if let Some(id) = pending.remove(&sequence) {
                            hub.store
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .hub_sms_result(id, status, &message_id)
                                .map_err(std::io::Error::other)?;
                        }
                    }
                    Action::RequestTimeout { .. } => {
                        return Err(std::io::Error::new(
                            std::io::ErrorKind::TimedOut,
                            "SMPP acknowledgment timed out",
                        ));
                    }
                    Action::Closed => return Ok(()),
                }
            }
            if stop.load(Ordering::Acquire) {
                return session.shutdown().await;
            }
            if session.state() == State::Bound && pending.is_empty() {
                let job = {
                    let mut store = hub.store.lock().unwrap_or_else(|e| e.into_inner());
                    if config.role == BindRole::Server {
                        store
                            .queue_hub_reports(network)
                            .map_err(std::io::Error::other)?;
                    }
                    store
                        .next_hub_sms(network, config.role == BindRole::Server)
                        .map_err(std::io::Error::other)?
                };
                if let Some(job) = job {
                    let sequence = session.send_message(job.body).await?;
                    hub.store
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .hub_sms_sending(job.id)
                        .map_err(std::io::Error::other)?;
                    pending.insert(sequence, job.id);
                }
            }
        }
    }
    .await;
    let shutdown = session.shutdown().await;
    while let Ok(Some(action)) = session.next().await {
        if let Action::MessageAck {
            sequence,
            status,
            message_id,
        } = action
            && let Some(id) = pending.remove(&sequence)
        {
            hub.store
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .hub_sms_result(id, status, &message_id)
                .map_err(std::io::Error::other)?;
        }
    }
    for id in pending.values() {
        hub.store
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retry_hub_sms(*id)
            .map_err(std::io::Error::other)?;
    }
    result.and(shutdown)
}

fn equal_secret(left: &[u8], right: &[u8]) -> bool {
    let mut difference = left.len() ^ right.len();
    for index in 0..left.len().max(right.len()) {
        difference |= usize::from(
            left.get(index).copied().unwrap_or_default()
                ^ right.get(index).copied().unwrap_or_default(),
        );
    }
    difference == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use smpp_core::{Address, MessageBody, PduReader, PduWriter, Session};
    use std::time::Instant;
    use tokio::net::TcpListener;

    #[test]
    fn credentials_follow_smpp_field_lengths_and_debug_never_contains_password() {
        let mut config = SmsHubConfig {
            enabled: true,
            system_id: "iden-site".into(),
            password: "secret12".into(),
            ..Default::default()
        };
        assert!(config.validate().is_ok());
        assert!(!format!("{config:?}").contains("secret12"));
        config.password.push('3');
        assert!(config.validate().is_err());
        config.password = "secret12".into();
        config.system_id = "x".repeat(SYSTEM_ID_MAX + 1);
        assert!(config.validate().is_err());
        assert!(!equal_secret(b"secret12", b"secret13"));
        assert!(!equal_secret(b"secret", b"secret\0"));
    }

    async fn exchange(role: BindRole) {
        let directory =
            std::env::temp_dir().join(format!("iden-smpp-session-{}", uuid::Uuid::new_v4()));
        let path = directory.join("state.sqlite");
        let config = crate::BtsConfig::parse(
            include_str!("../tests/data/bts.example.yaml"),
            std::path::Path::new("bts.example.yaml"),
        )
        .unwrap();
        let (hub, _, journal) =
            Hub::new(&path, &config, String::new(), directory.join("bts.yaml")).unwrap();
        hub.store
            .lock()
            .unwrap()
            .write_subscriber(crate::operations::proto::SubscriberWrite {
                name: "Recipient".into(),
                identity: "316010123450001".into(),
                identity_kind: crate::operations::proto::IdentityKind::Imsi as i32,
                enabled: true,
                phone_number: "1000".into(),
                ..Default::default()
            })
            .unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let client = TcpStream::connect(listener.local_addr().unwrap())
            .await
            .unwrap();
        let (server, _) = listener.accept().await.unwrap();
        let settings = SmsHubConfig {
            enabled: true,
            role,
            system_id: "iden-site".into(),
            password: "secret12".into(),
            ..Default::default()
        };
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = stop.clone();
        let worker = hub.clone();
        let task = tokio::spawn(async move {
            connection(&worker, &settings, "316-01", server, &stopping).await
        });
        let (read, write) = client.into_split();
        let mut reader = PduReader::new(read);
        let mut writer = PduWriter::new(write);
        let mut peer = Session::new(
            if role == BindRole::Server {
                smpp_core::Config::esme("iden-site", "secret12")
            } else {
                smpp_core::Config::smsc("hub")
            },
            Instant::now(),
        );
        if role == BindRole::Server {
            writer
                .send(&peer.bind(Instant::now()).unwrap())
                .await
                .unwrap();
        }
        loop {
            let pdu = tokio::time::timeout(IO_TIMEOUT, reader.next())
                .await
                .unwrap()
                .unwrap()
                .unwrap();
            for action in peer.handle(pdu, Instant::now()) {
                match action {
                    Action::BindRequest {
                        sequence,
                        system_id,
                        password,
                    } => {
                        assert_eq!(password, "secret12");
                        writer
                            .send(&peer.accept_bind(sequence, system_id, Instant::now()))
                            .await
                            .unwrap();
                    }
                    Action::Send(pdu) => writer.send(&pdu).await.unwrap(),
                    _ => {}
                }
            }
            if peer.state() == State::Bound {
                break;
            }
        }
        let (data_coding, text) = smpp_core::text::encode("Unicode 世界").unwrap();
        let (_, pdu) = peer
            .send_message(
                MessageBody {
                    source: Address::unknown("2000"),
                    destination: Address::unknown("1000"),
                    data_coding,
                    text,
                    ..Default::default()
                },
                Instant::now(),
            )
            .unwrap();
        writer.send(&pdu).await.unwrap();
        let reply = tokio::time::timeout(IO_TIMEOUT, reader.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert_eq!(reply.status, CommandStatus::Ok);
        match reply.body {
            smpp_core::Body::SubmitSmResp { message_id } => assert!(!message_id.is_empty()),
            smpp_core::Body::DeliverSmResp { message_id } => assert!(message_id.is_empty()),
            _ => panic!("message response"),
        }
        assert_eq!(
            hub.store.lock().unwrap().sms_messages().unwrap()[0].text,
            "Unicode 世界"
        );
        stop.store(true, Ordering::Release);
        let unbind = tokio::time::timeout(IO_TIMEOUT, reader.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert_eq!(unbind.body, smpp_core::Body::Unbind);
        for action in peer.handle(unbind, Instant::now()) {
            if let Action::Send(pdu) = action {
                writer.send(&pdu).await.unwrap();
            }
        }
        assert!(task.await.unwrap().is_ok());
        journal.finish();
        drop(hub);
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[tokio::test]
    async fn sms_hub_server_and_client_bind_roles_persist_before_acknowledgement() {
        exchange(BindRole::Server).await;
        exchange(BindRole::Client).await;
    }
}
