# SIP calling

SIP connects calls to a phone system or a provider. It is disabled by default. Speech conversion for these calls is experimental, and the audio quality is limited.

## Setup

SIP requires the libre library.

### Ubuntu

The `libre-dev` package is too old, so build libre from source:

```sh
sudo apt install build-essential cmake git libssl-dev pkg-config zlib1g-dev
git clone --depth 1 --branch v4.6.0 https://github.com/baresip/re.git
cd re
cmake -B build -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX=/usr/local
cmake --build build -j"$(nproc)"
sudo cmake --install build
sudo ldconfig
```

### macOS

```sh
brew install libre
```

## Configuration

Build with `--features uhd-backend,sip-backend` and add a `sip` section to the configuration:

```yaml
sip:
  enabled: true
  listen_addr: "192.0.2.10:5060"
  request_uri_template: "sip:{called}@sip.example.com:5060"
  from_domain: "sip.example.com"
  rtp_listen_addr: "192.0.2.10"
  auth:
    username: "ACCOUNT"
    password: "PASSWORD"
  registration:
    registrar_uri: "sip:sip.example.com:5060"
    from_uri: "sip:ACCOUNT@sip.example.com"
    contact_user: "ACCOUNT"
```

When a phone dials a number that no local subscriber has, the call goes out over SIP. An incoming SIP call to the phone number of a subscriber rings the phone of that subscriber.

## NAT

When the base station is behind NAT, set `rtp_advertise_addr` to the public IP address. Forward UDP ports 16000 to 16031 to the base station for audio.

## Calls to a talkgroup

`inbound_talkgroups` connects an incoming SIP call to a talkgroup. Add it to the `sip` section. This example connects calls for 333333 to talkgroup 1:

```yaml
sip:
  inbound_talkgroups:
    "333333": 1
```
