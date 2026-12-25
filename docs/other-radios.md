# Other radios

The base station also supports the LimeSDR, the bladeRF, SoapySDR devices and a radio on another machine. Install the build tools under [Setup](../README.md#setup) first. The UHD packages are not required for these radios.

## Drivers

Install the driver for the radio and build with its Cargo feature:

| Radio | Cargo feature | Ubuntu | macOS |
| --- | --- | --- | --- |
| LimeSDR | `lime-backend` | `sudo apt install liblimesuite-dev` | `brew install limesuite` |
| bladeRF | `bladerf-backend` | `sudo apt install libbladerf-dev` | `brew install libbladerf` |
| SoapySDR device | `soapy-backend` | `sudo apt install libsoapysdr-dev` | `brew install soapysdr` |

A SoapySDR device also requires the SoapySDR module for that device.

## Configuration

Start from the example configuration for the radio: `config/bts.lime.yaml`, `config/bts.bladerf.yaml` or `config/bts.plutosky.yaml`. For another SoapySDR device, start from the PlutoSky file and change the values under `radio`.

## Remote radio

The radio can be connected to another machine. `sdr-radiod` runs on that machine, and the base station connects to it over the network.

The daemon is part of the `sdr-hal` crate. Install the version that the base station uses:

```sh
cargo install sdr-hal --version 0.3.1 --features daemon,uhd-backend --bin sdr-radiod
```

Describe the radio in `radio.json`. This example is for a USRP B2xx:

```json
{
  "kind": "uhd",
  "device": "type=b200",
  "channel": 0,
  "antenna": "TX/RX",
  "rx_antenna": "RX2",
  "tx_gain_db": 50.0,
  "rx_gain_db": 20.0,
  "master_clock_rate": 25600000,
  "tx_sample_rate_hz": 800000,
  "tx_bandwidth_hz": 200000
}
```

Set the listen addresses in `daemon.json`:

```json
{
  "listen": "0.0.0.0:50710",
  "data_listen": "0.0.0.0:50711"
}
```

Then start the daemon:

```sh
sdr-radiod --radio-config radio.json --config daemon.json
```

The example accepts connections on every network interface, on ports 50710 and 50711. The daemon does not authenticate clients, so a firewall must restrict both ports to trusted hosts.

On the BTS host, set `radio.addr` in `config/bts.network.yaml` to the address of the daemon. The example value is for a daemon on the same host. Then start the cell with that file and `--features network-backend`.
