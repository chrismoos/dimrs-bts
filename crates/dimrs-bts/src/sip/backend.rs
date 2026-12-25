use std::sync::Arc;
use std::thread;

use crossbeam_channel::{Receiver, Sender};

use super::{Audio, Error, Event, SipConfig, config, transport};

const COMMAND_CAPACITY: usize = 64;
const EVENT_CAPACITY: usize = 64;
const GATEWAY_UNAVAILABLE_STATUS: u16 = crate::sip::status::SERVICE_UNAVAILABLE;
const RECONNECT_INITIAL: std::time::Duration = std::time::Duration::from_secs(1);
const RECONNECT_MAX: std::time::Duration = std::time::Duration::from_secs(30);

pub(super) enum Command {
    Dial {
        id: String,
        called: String,
        caller: String,
        audio: Audio,
    },
    Ringing(String),
    Answer(String),
    Release {
        id: String,
        status: u16,
    },
    Digit {
        id: String,
        digit: Option<u8>,
    },
}

struct Shared {
    commands: Sender<Command>,
    calls: Receiver<Event>,
    groups: Receiver<Event>,
    stop: Sender<()>,
    worker: std::sync::Mutex<Option<thread::JoinHandle<()>>>,
}

impl Drop for Shared {
    fn drop(&mut self) {
        let _ = self.stop.try_send(());
        if let Some(worker) = self
            .worker
            .get_mut()
            .expect("worker lock is not shared during drop")
            .take()
            && worker.join().is_err()
        {
            log::error!("SIP worker panicked during shutdown");
        }
    }
}

#[derive(Clone)]
pub(crate) struct Gateway(Arc<Shared>);

impl Gateway {
    pub fn start(config: SipConfig, rate: crate::VoiceCodec) -> Result<Self, Error> {
        config.validate().map_err(Error::Config)?;
        let (commands, receiver) = crossbeam_channel::bounded(COMMAND_CAPACITY);
        let (call_events, calls) = crossbeam_channel::bounded(EVENT_CAPACITY);
        let (group_events, groups) = crossbeam_channel::bounded(EVENT_CAPACITY);
        let (stop, stopped) = crossbeam_channel::bounded(1);
        let (ready_tx, ready_rx) = crossbeam_channel::bounded(1);
        let worker = thread::Builder::new()
            .name("iden-sip".to_owned())
            .spawn(move || {
                let connect = || {
                    transport::Transport::new(
                        config.clone(),
                        rate,
                        call_events.clone(),
                        group_events.clone(),
                    )
                };
                let mut transport = match connect() {
                    Ok(transport) => transport,
                    Err(error) => {
                        let _ = ready_tx.send(Err(error));
                        return;
                    }
                };
                if ready_tx.send(Ok(())).is_err() {
                    return;
                }
                while !transport.run(&receiver, &stopped) {
                    drop(transport);
                    let mut backoff = RECONNECT_INITIAL;
                    transport = loop {
                        // Sessions open at disconnect were already released with 503. A dial
                        // queued since then is ended the same way so its call clears now.
                        let mut stale = 0;
                        for command in receiver.try_iter() {
                            stale += 1;
                            if let Command::Dial { id, .. } = command {
                                let _ = call_events.try_send(Event::Ended {
                                    id,
                                    status: GATEWAY_UNAVAILABLE_STATUS,
                                });
                            }
                        }
                        if stale != 0 {
                            log::warn!(
                                "Discarded {stale} SIP commands while the gateway was down"
                            );
                        }
                        match stopped.recv_timeout(backoff) {
                            Err(crossbeam_channel::RecvTimeoutError::Timeout) => {}
                            Ok(()) | Err(crossbeam_channel::RecvTimeoutError::Disconnected) => {
                                return;
                            }
                        }
                        match connect() {
                            Ok(transport) => {
                                log::info!("Shared voice gateway reconnected");
                                break transport;
                            }
                            Err(error) => {
                                backoff = (backoff * 2).min(RECONNECT_MAX);
                                log::warn!(
                                    "Shared voice gateway reconnect failed: {error}. Retrying in {}s",
                                    backoff.as_secs()
                                );
                            }
                        }
                    };
                }
            })?;
        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Self(Arc::new(Shared {
                commands,
                calls,
                groups,
                stop,
                worker: std::sync::Mutex::new(Some(worker)),
            }))),
            Ok(Err(error)) => {
                if worker.join().is_err() {
                    log::error!("SIP startup worker panicked");
                }
                Err(error)
            }
            Err(_) => {
                if worker.join().is_err() {
                    log::error!("SIP startup worker panicked");
                }
                Err(Error::QueueFull)
            }
        }
    }

    fn command(&self, command: Command) -> Result<(), Error> {
        self.0
            .commands
            .try_send(command)
            .map_err(|_| Error::QueueFull)
    }

    pub fn dial(&self, id: String, called: String, caller: String) -> Result<Audio, Error> {
        if !config::valid_number(&called) || (!caller.is_empty() && !config::valid_number(&caller))
        {
            return Err(Error::Config(
                "SIP calling and called numbers must be digits with an optional leading +",
            ));
        }
        let audio = Audio::default();
        self.command(Command::Dial {
            id,
            called,
            caller,
            audio: audio.clone(),
        })?;
        Ok(audio)
    }

    pub fn ringing(&self, id: &str) -> Result<(), Error> {
        self.command(Command::Ringing(id.to_owned()))
    }
    pub fn answer(&self, id: &str) -> Result<(), Error> {
        self.command(Command::Answer(id.to_owned()))
    }
    pub fn release(&self, id: &str, status: u16) -> Result<(), Error> {
        self.command(Command::Release {
            id: id.to_owned(),
            status,
        })
    }
    pub fn digit(&self, id: &str, key: Option<u8>) -> Result<(), Error> {
        if key.is_some_and(|key| !b"0123456789*#ABCD".contains(&key)) {
            return Err(Error::Digit(key.expect("checked Some above")));
        }
        let digit = key;
        self.command(Command::Digit {
            id: id.to_owned(),
            digit,
        })
    }
    pub fn calls(&self) -> impl Iterator<Item = Event> + '_ {
        self.0.calls.try_iter()
    }
    pub fn groups(&self) -> impl Iterator<Item = Event> + '_ {
        self.0.groups.try_iter()
    }
}

#[cfg(test)]
#[path = "test_support.rs"]
pub(crate) mod test_support;
