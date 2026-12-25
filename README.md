# dimrs-bts

[![CI](https://github.com/chrismoos/dimrs-bts/actions/workflows/ci.yml/badge.svg)](https://github.com/chrismoos/dimrs-bts/actions/workflows/ci.yml)
[![Rust 1.96+](https://img.shields.io/badge/rust-1.96%2B-orange.svg)](Cargo.toml)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)

`dimrs-bts` is a DIMRS (iDEN) base station for software-defined radios. It supports phone registration, phone calls, SMS and push-to-talk, and it includes a browser console. DIMRS (Digital Integrated Mobile Radio System) is the ITU name for this type of system.

> Transmit only with authorization for the spectrum in use or in a shielded setup.

## Setup

These steps are for a USRP B2xx. For another radio, see [Other radios](docs/other-radios.md).

### Ubuntu

```sh
sudo apt update
sudo apt install build-essential pkg-config protobuf-compiler libclang-dev \
    libuhd-dev uhd-host rustup
rustup default stable
sudo uhd_images_downloader
```

### macOS

The packages are installed with Homebrew.

```sh
xcode-select --install
brew install pkgconf protobuf uhd rust
uhd_images_downloader
```

### Check the radio

Connect the USRP and check that UHD finds it:

```sh
uhd_find_devices
```

## Quick start

Edit `config/bts.uhd.yaml` for the radio, the frequency and the network that the phones expect. Then start the cell:

```sh
cargo run --release -p dimrs-bts --features uhd-backend -- --config config/bts.uhd.yaml
```

View the console at [http://127.0.0.1:8082](http://127.0.0.1:8082).

See [Getting started](docs/getting-started.md) for more details.

## Documentation

- [Getting started](docs/getting-started.md)
- [Configuration](docs/configuration.md)
- [Other radios](docs/other-radios.md)
- [SIP calling](docs/sip.md)
- [SMS hub](docs/sms.md)
- [Push-to-talk](docs/ptt.md)
- [Development](docs/development.md)

## License

The project is licensed under the Apache License 2.0. See [LICENSE](LICENSE) and the [third-party notices](THIRD-PARTY-NOTICES.txt).

iDEN is a trademark of Motorola. This project is not affiliated with or endorsed by Motorola.
