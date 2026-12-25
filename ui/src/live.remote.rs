pub mod socket {
    use prost::Message;
    use svelterust::prelude::*;
    use tokio_stream::StreamExt;
    use tonic::Request;

    use crate::operations::proto::{
        self, ConsoleAudioResult, ConsoleInput, ConsoleUpdate, console_input, console_update,
        operations_server::Operations,
    };
    use crate::operations::server::Service;

    async fn next_audio(
        audio: &mut Option<<Service as Operations>::ListenDispatchStream>,
    ) -> Option<Result<proto::DispatchAudioChunk, tonic::Status>> {
        match audio {
            Some(stream) => stream.next().await,
            None => std::future::pending().await,
        }
    }

    pub async fn live(
        socket: Socket<Binary, Binary>,
        State(service): State<Service>,
    ) -> Result<()> {
        let (sender, mut incoming) = socket.split();
        let mut snapshots = service.0.snapshots.subscribe();
        let mut audio = None;
        let initial = (**snapshots.borrow_and_update()).clone();
        let mut update = console_update::Update::Snapshot(Box::new(initial));
        loop {
            let packet = ConsoleUpdate {
                update: Some(update),
            };
            sender.send(Binary(packet.encode_to_vec().into())).await?;
            update = loop {
                tokio::select! {
                    change = snapshots.changed() => {
                        if change.is_err() {
                            return Ok(());
                        }
                        break console_update::Update::Snapshot(Box::new((**snapshots.borrow_and_update()).clone()));
                    }
                    chunk = next_audio(&mut audio) => {
                        match chunk {
                            Some(Ok(chunk)) => break console_update::Update::Audio(chunk),
                            Some(Err(error)) => {
                                audio = None;
                                break console_update::Update::ListenError(error.message().to_owned());
                            }
                            None => {
                                audio = None;
                                break console_update::Update::ListenError("Audio stream ended".into());
                            }
                        }
                    }
                    message = incoming.recv() => {
                        let Some(message) = message else {
                            return Ok(());
                        };
                        let Ok(Binary(bytes)) = message else {
                            continue;
                        };
                        let Ok(input) = ConsoleInput::decode(bytes) else {
                            continue;
                        };
                        match input.request {
                            Some(console_input::Request::Listen(request)) => {
                                match service.listen_dispatch(Request::new(request)).await {
                                    Ok(stream) => audio = Some(stream.into_inner()),
                                    Err(error) => {
                                        audio = None;
                                        break console_update::Update::ListenError(error.message().to_owned());
                                    }
                                }
                            }
                            Some(console_input::Request::StopListening(_)) => audio = None,
                            Some(console_input::Request::Audio(request)) => {
                                let dispatch_id = request.dispatch_id;
                                let sequence = request.sequence;
                                let error = service.push_dispatch_audio(Request::new(request)).await
                                    .err().map(|error| error.message().to_owned());
                                break console_update::Update::Upload(ConsoleAudioResult { dispatch_id, sequence, error });
                            }
                            None => {}
                        }
                    }
                }
            };
        }
    }
}
