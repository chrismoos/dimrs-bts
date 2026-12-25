use std::net::{SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

use super::*;

fn receive(socket: &UdpSocket, prefix: &str) -> (String, SocketAddr) {
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut bytes = [0u8; 8192];
    while Instant::now() < deadline {
        if let Ok((length, source)) = socket.recv_from(&mut bytes) {
            let message = String::from_utf8_lossy(&bytes[..length]).into_owned();
            if message.starts_with(prefix) {
                return (message, source);
            }
        }
    }
    panic!("did not receive {prefix}");
}

fn header<'a>(message: &'a str, name: &str) -> &'a str {
    message
        .lines()
        .find_map(|line| {
            line.split_once(':')
                .filter(|(key, _)| key.eq_ignore_ascii_case(name))
                .map(|(_, value)| value.trim())
        })
        .unwrap_or_else(|| panic!("missing {name}: {message}"))
}

fn response(request: &str, code: u16, contact: SocketAddr, body: &str) -> String {
    format!(
        "SIP/2.0 {code} Test\r\nVia: {}\r\nFrom: {}\r\nTo: {};tag=peer\r\nCall-ID: {}\r\nCSeq: {}\r\nContact: <sip:peer@{contact}>\r\nContent-Type: application/sdp\r\nContent-Length: {}\r\n\r\n{body}",
        header(request, "Via"),
        header(request, "From"),
        header(request, "To"),
        header(request, "Call-ID"),
        header(request, "CSeq"),
        body.len()
    )
}

fn next_event(gateway: &Gateway) -> Event {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(event) = gateway.calls().next() {
            return event;
        }
        assert!(Instant::now() < deadline, "SIP event timeout");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn native_sip_inbound_outbound_caller_id_media_dtmf_and_release() {
    for rate in [crate::VoiceCodec::Vselp8000, crate::VoiceCodec::Vselp4200] {
        native_sip_with_rate(rate);
    }
}

fn native_sip_with_rate(rate: crate::VoiceCodec) {
    let _ = env_logger::builder().is_test(true).try_init();
    let peer = UdpSocket::bind("127.0.0.1:0").unwrap();
    peer.set_read_timeout(Some(Duration::from_millis(50)))
        .unwrap();
    let peer_addr = peer.local_addr().unwrap();
    let listen = UdpSocket::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let media_peer = UdpSocket::bind("127.0.0.1:0").unwrap();
    media_peer
        .set_read_timeout(Some(Duration::from_millis(50)))
        .unwrap();
    let rtp_addr = UdpSocket::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let config = SipConfig {
        enabled: true,
        logging: SipLogging {
            sip_trace: true,
            sip_sdp: true,
        },
        listen_addr: listen,
        caller_id_override: Some("12025550123".into()),
        request_uri_template: format!("sip:{{called}}@{peer_addr}"),
        inbound_talkgroups: [("333333".to_owned(), 1)].into(),
        rtp_port_range: [rtp_addr.port(), rtp_addr.port()],
        auth: Some(SipAuth {
            username: "account".into(),
            password: "secret".into(),
        }),
        registration: Some(SipRegistration {
            registrar_uri: format!("sip:{peer_addr}"),
            from_uri: format!("sip:account@{peer_addr}"),
            contact_user: "account".into(),
            expires_secs: 300,
        }),
        ..SipConfig::default()
    };
    let gateway = Gateway::start(config, rate).unwrap();
    let (register, source) = receive(&peer, "REGISTER ");
    let challenge = response(&register, 401, peer_addr, "").replace("Content-Length:", "WWW-Authenticate: Digest realm=\"iden-test\",nonce=\"test-nonce\",algorithm=MD5,qop=\"auth\"\r\nContent-Length:");
    peer.send_to(challenge.as_bytes(), source).unwrap();
    let (authenticated, source) = receive(&peer, "REGISTER ");
    assert!(header(&authenticated, "Authorization").contains("username=\"account\""));
    assert!(!header(&authenticated, "Authorization").contains("secret"));
    peer.send_to(
        response(&authenticated, 200, peer_addr, "").as_bytes(),
        source,
    )
    .unwrap();
    let offer = format!(
        "v=0\r\nc=IN IP4 {}\r\nm=audio {} RTP/AVP 8 120\r\na=rtpmap:120 telephone-event/8000\r\n",
        peer_addr.ip(),
        media_peer.local_addr().unwrap().port()
    );
    let invite = format!(
        "INVITE sip:1001@{listen} SIP/2.0\r\nVia: SIP/2.0/UDP {peer_addr};branch=z9hG4bKinbound;rport\r\nMax-Forwards: 70\r\nFrom: <sip:1002@localhost>;tag=caller\r\nTo: <sip:1001@{listen}>\r\nCall-ID: inbound-test\r\nCSeq: 1 INVITE\r\nContact: <sip:1002@{peer_addr}>\r\nContent-Type: application/sdp\r\nContent-Length: {}\r\n\r\n{offer}",
        offer.len()
    );
    peer.send_to(invite.as_bytes(), listen).unwrap();
    let Event::Incoming {
        id,
        destination: Destination::SubscriberNumber(number),
        caller,
        audio,
    } = next_event(&gateway)
    else {
        panic!("expected inbound call");
    };
    assert_eq!((number.as_str(), caller.as_str()), ("1001", "1002"));
    gateway.ringing(&id).unwrap();
    receive(&peer, "SIP/2.0 180");
    gateway.answer(&id).unwrap();
    let (answered, _) = receive(&peer, "SIP/2.0 200");
    assert!(answered.contains("RTP/AVP 8 120"), "{answered}");
    let remote = cdma_voice_gw::media::parse_sdp_rtp_endpoint(
        answered.split_once("\r\n\r\n").unwrap().1.as_bytes(),
    )
    .unwrap();
    let ack = format!(
        "ACK sip:iden@{listen} SIP/2.0\r\nVia: SIP/2.0/UDP {peer_addr};branch=z9hG4bKack\r\nMax-Forwards: 70\r\nFrom: {}\r\nTo: {}\r\nCall-ID: inbound-test\r\nCSeq: 1 ACK\r\nContent-Length: 0\r\n\r\n",
        header(&answered, "From"),
        header(&answered, "To")
    );
    peer.send_to(ack.as_bytes(), listen).unwrap();
    assert!(matches!(next_event(&gateway), Event::Connected { .. }));
    for index in 0..6 {
        let packet =
            cdma_voice_gw::media::build_rtp_packet(8, index as u16, index * 160, 123, &[0xff; 160]);
        media_peer.send_to(&packet, remote).unwrap();
    }
    let deadline = Instant::now() + Duration::from_secs(3);
    while audio.downlink.is_empty() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        audio
            .downlink
            .pop()
            .expect("SIP PCM transcoded to iDEN")
            .codec(),
        rate
    );
    let deadline = Instant::now() + Duration::from_secs(3);
    let stats = loop {
        if let Some(stats) = audio.take_diagnostics()
            && stats.rtp_rx_packets >= 6
            && stats.gateway_voice_frames > 0
        {
            break stats;
        }
        assert!(
            Instant::now() < deadline,
            "gateway statistics did not reach the iDEN audio session"
        );
        std::thread::sleep(Duration::from_millis(10));
    };
    assert_eq!(stats.session_id, id);
    assert_eq!(
        stats.remote_address,
        media_peer.local_addr().unwrap().to_string()
    );
    assert!(stats.sampled_unix_ms > 0);
    gateway.digit(&id, Some(b'5')).unwrap();
    let mut bytes = [0u8; 2048];
    let mut dtmf = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(3);
    while dtmf.is_empty() && Instant::now() < deadline {
        if let Ok((length, _)) = media_peer.recv_from(&mut bytes) {
            let packet = cdma_voice_gw::media::parse_rtp_packet(&bytes[..length]).unwrap();
            if packet.payload_type == 120 {
                dtmf.push((packet.timestamp, packet.payload.to_vec()));
            }
        }
    }
    assert_eq!(dtmf[0].1[0], 5);
    gateway.digit(&id, None).unwrap();
    let mut ends = 0;
    while ends < 3 && Instant::now() < deadline {
        if let Ok((length, _)) = media_peer.recv_from(&mut bytes) {
            let packet = cdma_voice_gw::media::parse_rtp_packet(&bytes[..length]).unwrap();
            if packet.payload_type == 120 {
                assert_eq!(packet.timestamp, dtmf[0].0);
                if packet.payload[1] & 0x80 != 0 {
                    ends += 1;
                }
            }
        }
    }
    assert_eq!(ends, 3);
    let bye = ack
        .replace("ACK sip:", "BYE sip:")
        .replace("CSeq: 1 ACK", "CSeq: 2 BYE")
        .replace("branch=z9hG4bKack", "branch=z9hG4bKbye");
    peer.send_to(bye.as_bytes(), listen).unwrap();
    receive(&peer, "SIP/2.0 200");
    assert!(matches!(next_event(&gateway), Event::Ended { .. }));

    let outgoing_audio = gateway
        .dial(
            "outbound-test".to_owned(),
            "2000".to_owned(),
            "1001".to_owned(),
        )
        .unwrap();
    let (outgoing, source) = receive(&peer, "INVITE ");
    assert!(outgoing.starts_with(&format!("INVITE sip:2000@{peer_addr}")));
    assert!(header(&outgoing, "From").contains("sip:12025550123@iden.local"));
    peer.send_to(response(&outgoing, 180, peer_addr, "").as_bytes(), source)
        .unwrap();
    assert!(matches!(
        next_event(&gateway),
        Event::Progress {
            ringing: true,
            early_media: false,
            ..
        }
    ));
    peer.send_to(
        response(&outgoing, 183, peer_addr, &offer).as_bytes(),
        source,
    )
    .unwrap();
    assert!(matches!(
        next_event(&gateway),
        Event::Progress {
            ringing: false,
            early_media: true,
            ..
        }
    ));
    let early_remote = cdma_voice_gw::media::parse_sdp_rtp_endpoint(
        outgoing.split_once("\r\n\r\n").unwrap().1.as_bytes(),
    )
    .unwrap();
    outgoing_audio
        .uplink
        .push(
            crate::voice::Encoder::new(rate)
                .encode(&vec![0.0; rate.samples()])
                .unwrap(),
        )
        .unwrap();
    for index in 0..6 {
        let packet =
            cdma_voice_gw::media::build_rtp_packet(8, index as u16, index * 160, 456, &[0xd5; 160]);
        media_peer.send_to(&packet, early_remote).unwrap();
    }
    let deadline = Instant::now() + Duration::from_secs(3);
    while outgoing_audio.downlink.is_empty() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        outgoing_audio
            .downlink
            .pop()
            .expect("provisional RTP crosses gRPC before answer")
            .codec(),
        rate
    );
    assert_eq!(
        outgoing_audio.uplink.len(),
        1,
        "microphone frames must remain gated before answer"
    );
    assert!(
        gateway.calls().next().is_none(),
        "early media must not emit Connected"
    );
    peer.send_to(
        response(&outgoing, 200, peer_addr, &offer).as_bytes(),
        source,
    )
    .unwrap();
    receive(&peer, "ACK ");
    assert!(matches!(next_event(&gateway), Event::Connected { .. }));
    gateway.release("outbound-test", 487).unwrap();
    let (bye, source) = receive(&peer, "BYE ");
    peer.send_to(response(&bye, 200, peer_addr, "").as_bytes(), source)
        .unwrap();
    assert!(matches!(next_event(&gateway), Event::Ended { .. }));
    let invite = invite
        .replace("sip:1001@", "sip:333333@")
        .replace("inbound-test", "group-test")
        .replace("z9hG4bKinbound", "z9hG4bKgroup");
    peer.send_to(invite.as_bytes(), listen).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    let group = loop {
        if let Some(event) = gateway.groups().next() {
            break event;
        }
        assert!(Instant::now() < deadline, "group event timeout");
        std::thread::sleep(Duration::from_millis(5));
    };
    let Event::Incoming {
        id,
        destination: Destination::Talkgroup(1),
        audio: group_audio,
        ..
    } = group
    else {
        panic!("expected group page");
    };
    gateway.answer(&id).unwrap();
    let (answered, _) = receive(&peer, "SIP/2.0 200");
    let ack = ack
        .replace("inbound-test", "group-test")
        .replace(header(&ack, "To"), header(&answered, "To"));
    peer.send_to(ack.as_bytes(), listen).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(Event::Connected { .. }) = gateway.groups().next() {
            break;
        }
        assert!(Instant::now() < deadline, "group connection timeout");
        std::thread::sleep(Duration::from_millis(5));
    }
    let group_remote = cdma_voice_gw::media::parse_sdp_rtp_endpoint(
        answered.split_once("\r\n\r\n").unwrap().1.as_bytes(),
    )
    .unwrap();
    for index in 0..6 {
        let packet =
            cdma_voice_gw::media::build_rtp_packet(8, index as u16, index * 160, 789, &[0x80; 160]);
        media_peer.send_to(&packet, group_remote).unwrap();
    }
    let deadline = Instant::now() + Duration::from_secs(3);
    while group_audio.downlink.is_empty() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        group_audio
            .downlink
            .pop()
            .expect("talkgroup RTP crosses gRPC")
            .codec(),
        rate
    );
    gateway.release(&id, 200).unwrap();
    let (bye, source) = receive(&peer, "BYE ");
    peer.send_to(response(&bye, 200, peer_addr, "").as_bytes(), source)
        .unwrap();
}
