use std::collections::BTreeMap;
use std::net::{IpAddr, SocketAddr};

use serde::Deserialize;

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SipConfig {
    pub enabled: bool,
    #[cfg(feature = "sip-backend")]
    pub gateway: Option<cdma_voice_gw::config::VoiceGatewayConfig>,
    pub listen_addr: SocketAddr,
    pub transport: String,
    pub logging: SipLogging,
    #[cfg(feature = "sip-backend")]
    pub nat: cdma_voice_gw::config::NatConfig,
    pub request_uri_template: String,
    pub from_domain: String,
    pub caller_id_override: Option<String>,
    pub rtp_listen_addr: IpAddr,
    pub rtp_advertise_addr: Option<IpAddr>,
    pub rtp_port_range: [u16; 2],
    pub auth: Option<SipAuth>,
    pub registration: Option<SipRegistration>,
    pub inbound_talkgroups: BTreeMap<String, u32>,
    pub talker_id: u32,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SipLogging {
    pub sip_trace: bool,
    pub sip_sdp: bool,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SipAuth {
    pub username: String,
    pub password: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SipRegistration {
    pub registrar_uri: String,
    pub from_uri: String,
    pub contact_user: String,
    #[serde(default = "registration_expiry")]
    pub expires_secs: u32,
}

fn registration_expiry() -> u32 {
    300
}

impl std::fmt::Debug for SipAuth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SipAuth")
            .field("username", &self.username)
            .finish_non_exhaustive()
    }
}

impl Default for SipConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            #[cfg(feature = "sip-backend")]
            gateway: None,
            listen_addr: "127.0.0.1:5060".parse().expect("constant address"),
            transport: "udp".to_owned(),
            logging: SipLogging::default(),
            #[cfg(feature = "sip-backend")]
            nat: cdma_voice_gw::config::NatConfig::default(),
            request_uri_template: "sip:{called}@127.0.0.1:5061".to_owned(),
            from_domain: "iden.local".to_owned(),
            caller_id_override: None,
            rtp_listen_addr: "127.0.0.1".parse().expect("constant address"),
            rtp_advertise_addr: None,
            rtp_port_range: [16000, 16031],
            auth: None,
            registration: None,
            inbound_talkgroups: BTreeMap::new(),
            talker_id: crate::control::NETWORK_TALKER_ID,
        }
    }
}

impl SipConfig {
    pub(crate) fn validate(&self) -> Result<(), &'static str> {
        const MAX_DISPATCH_ID: u32 = 0xff_ffff;
        if !self.enabled {
            return Ok(());
        }
        if self.listen_addr.ip().is_unspecified() || self.listen_addr.port() == 0 {
            return Err("sip.listen_addr requires a concrete IP and nonzero port");
        }
        if !matches!(self.transport.as_str(), "udp" | "tcp" | "tls") {
            return Err("sip.transport must be udp, tcp, or tls");
        }
        if !self.request_uri_template.starts_with("sip:")
            || !self.request_uri_template.contains("{called}")
            || self.request_uri_template.contains(['\r', '\n', '\0'])
        {
            return Err("sip.request_uri_template requires a SIP URI containing {called}");
        }
        if self.from_domain.is_empty() || self.from_domain.contains(['\r', '\n', '\0', '@', ' ']) {
            return Err("sip.from_domain is invalid");
        }
        let advertised = self.rtp_advertise_addr.unwrap_or(self.rtp_listen_addr);
        if advertised.is_unspecified()
            || advertised.is_multicast()
            || advertised.is_ipv4() != self.rtp_listen_addr.is_ipv4()
        {
            return Err("sip RTP requires a concrete advertised IP of the same address family");
        }
        if self.rtp_port_range[0] == 0 || self.rtp_port_range[0] > self.rtp_port_range[1] {
            return Err("sip.rtp_port_range is invalid");
        }
        if let Some(registration) = &self.registration
            && (!registration.registrar_uri.starts_with("sip:")
                || !registration.from_uri.starts_with("sip:")
                || registration.registrar_uri.contains(['\r', '\n', '\0'])
                || registration.from_uri.contains(['\r', '\n', '\0'])
                || registration.contact_user.is_empty()
                || registration
                    .contact_user
                    .contains(['\r', '\n', '\0', ' ', '@'])
                || !(60..=86400).contains(&registration.expires_secs))
        {
            return Err("sip.registration has invalid URI, contact, or expiry");
        }
        for (number, group) in &self.inbound_talkgroups {
            if !valid_number(number) || *group == 0 || *group > MAX_DISPATCH_ID {
                return Err(
                    "sip.inbound_talkgroups requires unique destinations and valid group IDs",
                );
            }
        }
        if self.talker_id == 0 || self.talker_id > MAX_DISPATCH_ID {
            return Err("sip.talker_id is invalid");
        }
        Ok(())
    }
}

pub(crate) fn valid_number(value: &str) -> bool {
    const MAX_DIGITS: usize = 20;
    !value.is_empty()
        && value.len() <= MAX_DIGITS
        && value
            .bytes()
            .enumerate()
            .all(|(index, byte)| byte.is_ascii_digit() || (index == 0 && byte == b'+'))
        && value.bytes().any(|byte| byte.is_ascii_digit())
}
