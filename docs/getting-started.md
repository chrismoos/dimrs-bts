# Getting started

This guide starts a cell with a USRP B2xx. Install the packages under [Setup](../README.md#setup) first. For another radio, see [Other radios](other-radios.md).

## Edit the configuration

Set these values in `config/bts.uhd.yaml`:

| Setting | Purpose |
| --- | --- |
| `radio.device` | Selects the radio. `type=b200` selects any B2xx. Add a serial number when several devices are connected. |
| `radio.tx_gain_db` | Sets the transmit gain for the connected RF equipment. |
| `cell.carrier` | Sets the downlink and uplink frequencies. |
| `cell.mcc`, `cell.ndc` and `cell.operator_codes` | Set the network identity that is programmed into the phones. |

See [Configuration](configuration.md) for more details.

## Start the cell

Start the cell:

```sh
cargo run --release -p dimrs-bts --features uhd-backend -- --config config/bts.uhd.yaml
```

The cell starts transmitting immediately, and the `cell up:` log line reports its frequencies. With `--serve-only`, the console starts but the cell does not transmit until **Start cell** is selected.

Open the console at `http://127.0.0.1:8082`. `--web-listen` changes the address.

## Radio timing

The base station receives from phones only when it knows the delay between the transmit and receive paths of the radio. It measures this delay each time it opens the radio. The radio transmits short test signals on the downlink frequency and receives them itself.

The log contains `loop delay: measured` when the measurement succeeds. When it contains `loop delay: not measured`, or when phones cannot register and the log contains `sits off the sub-slot grid`, use one of these settings:

- Set [`radio.rx_to_tx_delay_ns`](configuration.md#radio) to a known delay. The base station then does not measure it.
- Set [`uplink.auto_calibrate`](configuration.md#uplink-timing) to correct the timing from the first phone transmissions.
