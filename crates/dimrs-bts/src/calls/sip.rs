//! SIP call progress mapped to GSM 04.08 call setup and clearing.

use super::*;
use crate::sip::{Audio, Destination, Event, Gateway, SpeechFrames};

pub(super) struct SipCall {
    pub session: String,
    pub audio: Audio,
    pub incoming: bool,
    pub connected: bool,
    pub ringing: bool,
    pub early_media: bool,
    pub early_media_signaled: bool,
    pub alerted: bool,
    pub answered: bool,
    pub ended: bool,
    pub release_status: u16,
    pub end_cause: u8,
}

impl SipCall {
    pub(super) fn permits_downlink(&self, state: i32) -> bool {
        !self.ended
            && (state == CallState::Connected as i32
                || (!self.incoming
                    && self.early_media
                    && matches!(
                        CallState::try_from(state),
                        Ok(CallState::Setup | CallState::Ringing)
                    )))
    }
}

impl CallController {
    pub(crate) fn with_sip(mut self, gateway: Option<Gateway>) -> Self {
        self.sip = gateway;
        self
    }

    pub fn has_sip_audio(&self, assignment: Assignment) -> bool {
        self.jobs.iter().any(|(id, job)| {
            job.assignment == Some(assignment)
                && job.record.state == CallState::Connected as i32
                && self.sip_calls.contains_key(id)
        })
    }

    pub fn receive_sip_audio(&self, assignment: Assignment, frames: SpeechFrames) {
        if let Some(call) = self.jobs.iter().find_map(|(id, job)| {
            (job.assignment == Some(assignment) && job.record.state == CallState::Connected as i32)
                .then(|| self.sip_calls.get(id))
                .flatten()
        }) {
            if call.audio.uplink.is_full() {
                call.audio.uplink.pop();
            }
            if call.audio.uplink.push(frames).is_err() {
                log::warn!("SIP uplink speech queue full");
            }
        }
    }

    pub(super) fn poll_sip(&mut self, ledger: &mut Ledger) -> Result<Vec<CallUpdate>, BtsError> {
        for (&id, call) in &self.sip_calls {
            if let Some(diagnostics) = call.audio.take_diagnostics() {
                ledger.record_media(
                    crate::operations::proto::RecordKind::Call,
                    id,
                    &self.run,
                    &diagnostics,
                )?;
            }
        }
        let Some(gateway) = self.sip.clone() else {
            return Ok(Vec::new());
        };
        let mut updates = Vec::new();
        for event in gateway.calls() {
            match event {
                Event::Incoming {
                    id,
                    destination: Destination::SubscriberNumber(number),
                    caller,
                    audio,
                } => {
                    let Some(imsi) = ledger.imsi_for_number(&number)? else {
                        crate::sip::release_or_log(&gateway, &id, crate::sip::status::NOT_FOUND);
                        continue;
                    };
                    let enabled = ledger.subscribers()?.iter().any(|subscriber| {
                        subscriber.identity == imsi
                            && subscriber.enabled
                            && !subscriber.deleted
                            && subscriber.identity_kind
                                == crate::operations::proto::IdentityKind::Imsi as i32
                    });
                    let busy = ledger.calls()?.iter().any(|call| {
                        call.recipient_imsi == imsi
                            && !matches!(
                                CallState::try_from(call.state),
                                Ok(CallState::Ended | CallState::Failed)
                            )
                    });
                    if !enabled || busy || ledger.sms_tmsi(&self.network, &imsi).is_err() {
                        crate::sip::release_or_log(&gateway, &id, crate::sip::status::BUSY_HERE);
                        continue;
                    }
                    let record = ledger.queue_call(crate::operations::proto::StartCallRequest {
                        recipient_imsi: imsi,
                        caller_number: caller,
                        request_id: id.clone(),
                    })?;
                    self.sip_calls.insert(
                        record.id,
                        SipCall {
                            session: id,
                            audio,
                            incoming: true,
                            connected: false,
                            ringing: false,
                            early_media: false,
                            early_media_signaled: false,
                            alerted: false,
                            answered: false,
                            ended: false,
                            release_status: crate::sip::status::REQUEST_TERMINATED,
                            end_cause: CAUSE_NORMAL_CLEARING,
                        },
                    );
                }
                Event::Incoming { .. } => {}
                Event::Progress {
                    id,
                    ringing,
                    early_media,
                } => {
                    if let Some(call) = self.sip_calls.values_mut().find(|call| call.session == id)
                    {
                        if early_media && !call.early_media {
                            log::info!(
                                "SIP early media available: session={id}. Playing provider audio before answer"
                            );
                        }
                        call.ringing |= ringing;
                        call.early_media |= early_media;
                    }
                }
                Event::Connected { id } => {
                    if let Some(call) = self.sip_calls.values_mut().find(|call| call.session == id)
                    {
                        call.connected = true;
                    }
                }
                Event::Ended { id, status } => {
                    if let Some((&call_id, call)) = self
                        .sip_calls
                        .iter_mut()
                        .find(|(_, call)| call.session == id)
                    {
                        call.ended = true;
                        call.end_cause = match status {
                            crate::sip::status::BUSY_HERE | crate::sip::status::BUSY_EVERYWHERE => {
                                CAUSE_USER_BUSY
                            }
                            crate::sip::status::NOT_FOUND
                            | crate::sip::status::ADDRESS_INCOMPLETE => CAUSE_INVALID_NUMBER,
                            crate::sip::status::REQUEST_TIMEOUT
                            | crate::sip::status::TEMPORARILY_UNAVAILABLE => CAUSE_NO_ANSWER,
                            status if crate::sip::status::SERVER_ERRORS.contains(&status) => {
                                CAUSE_SERVICE_UNAVAILABLE
                            }
                            _ => CAUSE_NORMAL_CLEARING,
                        };
                        ledger.cancel_call(call_id)?;
                        log::info!("SIP remote call ended: call={call_id} status={status}");
                    }
                }
            }
        }
        let mut finished = Vec::new();
        for (&id, call) in &mut self.sip_calls {
            let record = ledger.call(id)?;
            if !call.incoming
                && !call.connected
                && !call.ended
                && !record.cancellation_requested
                && matches!(
                    CallState::try_from(record.state),
                    Ok(CallState::Setup | CallState::Ringing)
                )
                && let Some(job) = self.jobs.get(&id)
                && let Some(assignment) = job.assignment
            {
                let mut messages = Vec::new();
                let alerting = call.ringing && !call.alerted;
                let ti = job.mobile_ti ^ TRANSACTION_DIRECTION_FLAG;
                if alerting {
                    messages.push(alerting_message(
                        ti,
                        (!call.early_media).then_some(GsmSignalMeaning::RingBackToneOn),
                    )?);
                    call.alerted = true;
                }
                if call.early_media
                    && (!call.early_media_signaled || alerting)
                    && assignment.channel_type == dimrs_l3::ie::ChannelType::TchSingleUser
                {
                    const SERVING_PUBLIC_NETWORK: u8 = 2;
                    // GSM 04.08 §10.5.4.21 description 8 announces in-band information.
                    const IN_BAND_INFORMATION_AVAILABLE: u8 = 8;
                    messages.push(
                        dimrs_l3::call_control::DiagnosticMessage::Progress {
                            location: SERVING_PUBLIC_NETWORK,
                            description: IN_BAND_INFORMATION_AVAILABLE,
                        }
                        .encode(ti)?,
                    );
                    call.early_media_signaled = true;
                }
                if !messages.is_empty() {
                    updates.push(CallUpdate {
                        assignment,
                        messages,
                        finished: false,
                        request_transfer: false,
                    });
                }
            }
            match CallState::try_from(record.state) {
                Ok(CallState::Ringing) if call.incoming && !call.alerted => {
                    if let Err(error) = gateway.ringing(&call.session) {
                        log::warn!("SIP ringing failed: session={} error={error}", call.session);
                        ledger.call_status(
                            id,
                            &self.run,
                            CallState::Failed,
                            "SIP gateway unavailable",
                        )?;
                    }
                    call.alerted = true;
                }
                Ok(CallState::Connected)
                    if call.incoming
                        && !call.answered
                        && !call.ended
                        && !record.cancellation_requested =>
                {
                    if let Err(error) = gateway.answer(&call.session) {
                        log::warn!("SIP answer failed: session={} error={error}", call.session);
                        ledger.call_status(
                            id,
                            &self.run,
                            CallState::Failed,
                            "SIP gateway unavailable",
                        )?;
                    }
                    call.answered = true;
                }
                Ok(CallState::Clearing | CallState::Ended | CallState::Failed) => {
                    if !call.ended {
                        crate::sip::release_or_log(
                            &gateway,
                            &call.session,
                            if record.state == CallState::Failed as i32 {
                                crate::sip::status::TEMPORARILY_UNAVAILABLE
                            } else {
                                call.release_status
                            },
                        );
                        call.ended = true;
                    }
                    if matches!(
                        CallState::try_from(record.state),
                        Ok(CallState::Ended | CallState::Failed)
                    ) {
                        finished.push(id);
                    }
                }
                _ => {}
            }
        }
        for id in finished {
            self.sip_calls.remove(&id);
        }
        Ok(updates)
    }
}
