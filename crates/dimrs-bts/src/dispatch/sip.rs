use super::*;
use crate::sip::{Audio, Destination, Event, Gateway};

pub(super) struct SipDispatch {
    pub session: String,
    pub audio: Audio,
    answered: bool,
    pub ended: bool,
}

impl DispatchController {
    pub(crate) fn with_sip(mut self, gateway: Option<Gateway>, talker_id: u32) -> Self {
        self.sip = gateway;
        self.sip_talker_id = talker_id;
        self
    }

    pub(super) fn poll_sip(&mut self, ledger: &mut Ledger) -> Result<(), BtsError> {
        for (&id, call) in &self.sip_calls {
            if let Some(diagnostics) = call.audio.take_diagnostics() {
                ledger.record_media(
                    crate::operations::proto::RecordKind::Dispatch,
                    id,
                    &self.run,
                    &diagnostics,
                )?;
            }
        }
        let Some(gateway) = self.sip.clone() else {
            return Ok(());
        };
        for event in gateway.groups() {
            match event {
                Event::Incoming {
                    id,
                    destination: Destination::Talkgroup(group_id),
                    caller,
                    audio,
                } => {
                    let request = crate::operations::proto::StartDispatchRequest {
                        network: self.network.clone(),
                        group_id,
                        talker_id: self.sip_talker_id,
                        duration_ms: super::UNTIL_ENDED_MS,
                        request_id: id.clone(),
                    };
                    let record = match ledger.queue_dispatch(request) {
                        Ok(record) => record,
                        Err(crate::operations::StoreError::Invalid(detail)) => {
                            log::warn!(
                                "SIP group unavailable: session={id} group={group_id} detail={detail}"
                            );
                            crate::sip::release_or_log(
                                &gateway,
                                &id,
                                crate::sip::status::TEMPORARILY_UNAVAILABLE,
                            );
                            continue;
                        }
                        Err(error) => return Err(error.into()),
                    };
                    log::info!(
                        "SIP dispatch incoming: dispatch={} caller={caller} group={group_id}",
                        record.id
                    );
                    self.sip_calls.insert(
                        record.id,
                        SipDispatch {
                            session: id,
                            audio,
                            answered: false,
                            ended: false,
                        },
                    );
                }
                Event::Ended { id, .. } => {
                    if let Some((&dispatch_id, call)) = self
                        .sip_calls
                        .iter_mut()
                        .find(|(_, call)| call.session == id)
                    {
                        call.ended = true;
                        ledger.cancel_dispatch(dispatch_id)?;
                    }
                }
                _ => {}
            }
        }
        let mut finished = Vec::new();
        for (&id, call) in &mut self.sip_calls {
            let record = ledger.dispatch_call(id)?;
            match DispatchState::try_from(record.state) {
                Ok(DispatchState::Granted)
                    if !call.answered && !call.ended && !record.cancellation_requested =>
                {
                    if let Err(error) = gateway.answer(&call.session) {
                        log::warn!(
                            "SIP group answer failed: session={} error={error}",
                            call.session
                        );
                        call.ended = true;
                    }
                    call.answered = true;
                }
                Ok(DispatchState::Ended | DispatchState::Failed) => {
                    if !call.ended {
                        crate::sip::release_or_log(
                            &gateway,
                            &call.session,
                            if record.state == DispatchState::Failed as i32 {
                                crate::sip::status::TEMPORARILY_UNAVAILABLE
                            } else {
                                crate::sip::status::REQUEST_TERMINATED
                            },
                        );
                    }
                    finished.push(id);
                }
                _ => {}
            }
        }
        for id in finished {
            self.sip_calls.remove(&id);
        }
        Ok(())
    }
}
