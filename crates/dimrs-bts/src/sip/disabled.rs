use super::{Audio, Error, Event, SipConfig};

#[derive(Clone)]
pub(crate) struct Gateway;

impl Gateway {
    pub fn start(_: SipConfig, _: crate::VoiceCodec) -> Result<Self, Error> {
        Err(Error::NotBuilt)
    }
    pub fn dial(&self, _: String, _: String, _: String) -> Result<Audio, Error> {
        Err(Error::NotBuilt)
    }
    pub fn ringing(&self, _: &str) -> Result<(), Error> {
        Err(Error::NotBuilt)
    }
    pub fn answer(&self, _: &str) -> Result<(), Error> {
        Err(Error::NotBuilt)
    }
    pub fn release(&self, _: &str, _: u16) -> Result<(), Error> {
        Err(Error::NotBuilt)
    }
    pub fn digit(&self, _: &str, _: Option<u8>) -> Result<(), Error> {
        Err(Error::NotBuilt)
    }
    pub fn calls(&self) -> std::iter::Empty<Event> {
        std::iter::empty()
    }
    pub fn groups(&self) -> std::iter::Empty<Event> {
        std::iter::empty()
    }
}
