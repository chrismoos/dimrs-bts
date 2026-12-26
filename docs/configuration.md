# Configuration

One YAML file configures the cell. `--config` specifies the file, and changes apply the next time the cell starts. This example contains the settings that a cell normally needs:

```yaml
radio:
  kind: uhd
  device: "type=b200"
  tx_gain_db: 50.0
  rx_gain_db: 20.0
  sample_rate_hz: 800000

cell:
  carrier: 788
  color_code: 4
  mcc: 316
  ndc: 1
  operator_codes: [5]
  cell_id: 48

registration:
  allow_unknown: true
  group_ids: [1]
```

A setting that is not described on this page is for advanced tuning. Its default works for iDEN phones.

## Radio

These settings are under `radio`:

| Setting | Default | Description |
|---|---|---|
| `kind` | required | Selects the driver: `uhd`, `network`, `soapy`, `lime` or `blade_rf`. `noop` runs without a radio. |
| `device` | | Selects the radio to open, for example `type=b200`. |
| `tx_gain_db` | radio default | Sets the transmit gain. Start with a low value and increase it slowly. |
| `rx_gain_db` | radio default | Sets the receive gain. |
| `sample_rate_hz` | required | Sets the sample rate. The examples use 800000. |
| `tx_level_db` | `auto` | Sets the level of the digital signal in decibels. `auto` selects the highest level that does not clip. Use `tx_gain_db` to change the transmit power. |
| `tx_lo_offset_hz` | `0` | Moves the transmit local oscillator away from the carrier by this number of hertz, for example `100000`. The carrier frequency does not change. Leakage from the oscillator can lower the signal quality until phones show no signal bars. A network radio keeps the offset of the daemon when this is omitted, and a daemon in composite mode always uses its own offset. |
| `tx_bandwidth_hz` | `200000` | Sets the analog transmit bandwidth. The default increases by twice `tx_lo_offset_hz`. |
| `rx_bandwidth_hz` | sample rate | Sets the analog receive bandwidth. |
| `rx_to_tx_delay_ns` | measured | Sets the delay of the radio in nanoseconds. The value is negative when the radio receives its own signal late. See [Radio timing](getting-started.md#radio-timing). |

These settings apply when `kind` is `network`:

| Setting | Default | Description |
|---|---|---|
| `addr` | | Sets the address of the radio daemon, for example `192.0.2.20:50710`. |
| `network_tx_gain_db` | daemon setting | Sets the transmit gain of the remote radio. The cell does not start if the daemon does not allow clients to control the gain. |

## Frequency

These settings are under `band_plan`:

| Setting | Default | Description |
|---|---|---|
| `downlink_base_hz` | `851000000` | Sets the downlink frequency of carrier 0. |
| `uplink_base_hz` | `806000000` | Sets the uplink frequency of carrier 0. |

The base station calculates each frequency from `cell.carrier`:

```text
downlink = downlink_base_hz + carrier x 12500
uplink   = uplink_base_hz + carrier x 12500
```

With the default values, carrier 788 has a downlink of 860.850 MHz and an uplink of 815.850 MHz. Some networks use base frequencies of 850 MHz and 805 MHz. For those networks, set both values.

## Cell

These settings are under `cell`:

| Setting | Default | Description |
|---|---|---|
| `carrier` | required | Sets the carrier number. |
| `color_code` | required | Sets the color code, from 0 to 15. Phones ignore a cell with the wrong color code. |
| `mcc` | required | Sets the country code of the network. |
| `ndc` | required | Sets the network code. |
| `operator_codes` | `[]` | Lists the operator codes that the phones look for. |
| `cell_id` | required | Sets the cell number. Any number can be used. |
| `ndc_digits` | `2` | Sets the number of digits in `ndc`. With `2`, the cell sends `1` as `01`. |
| `service_area_id` | `1` | Sets the service area that the cell broadcasts. |
| `regional_network_code` | `660` | Sets the regional network that the cell broadcasts. |

`mcc`, `ndc` and `operator_codes` together identify the network. A phone joins only the networks that it is programmed for.

## Uplink timing

These settings are under `uplink`. [Radio timing](getting-started.md#radio-timing) describes how the base station measures the delay of the radio.

| Setting | Default | Description |
|---|---|---|
| `auto_calibrate` | `false` | Measures the timing offset from the first phone transmissions after each start and corrects it. Use it for a radio with an offset that changes at each start. |
| `basic_min_sync_score` | `0.85` | Sets the minimum sync score for decoding a transmission. Decrease it when the uplink is weak. |

## Registration

These settings are under `registration`:

| Setting | Default | Description |
|---|---|---|
| `allow_unknown` | `true` | Lets any phone register. When it is `false`, only phones with a subscriber can register. The identity of the phone is not verified in either case. |
| `group_ids` | `[1]` | Lists the talkgroups that every phone joins, at most two. |
| `request_imei` | `true` | Requests the IMEI of each phone. |

## Calls

These settings are under `calls`:

| Setting | Default | Description |
|---|---|---|
| `unmatched_number_audio` | none | Sets a recording that plays when a phone dials an unknown number. The file must be a mono, 16-bit WAV at 8000 Hz, and at most 60 seconds long. |
| `unmatched_number_audio_loop` | `false` | Repeats the recording. |

When SIP is enabled, unknown numbers go to SIP and the recording does not play.

## Optional features

These settings enable features that have their own page:

| Setting | Purpose | Guide |
|---|---|---|
| `dispatch.forward_speech` | Forwards push-to-talk speech between handsets. | [Push-to-talk](ptt.md) |
| `sip` | Connects calls to a SIP phone system. | [SIP calling](sip.md) |
| `sms_hub` | Exchanges texts with other sites. | [SMS hub](sms.md) |

## Real-time scheduling

These settings are under `realtime`:

| Setting | Default | Description |
|---|---|---|
| `enabled` | `true` | Requests real-time scheduling for the threads that send and receive radio samples. |
| `tx_priority` | `80` | Sets the priority of the transmit thread on Linux, from 1 to 99. |
| `rx_priority` | `75` | Sets the priority of the receive thread on Linux, from 1 to 99. |
| `driver_priority` | `70` | Sets the priority of the radio driver on Linux, from 1 to 99. |

Linux allows this only with permission. Run the cell with `sudo`, or grant the permission to the binary after each build:

```sh
sudo setcap cap_sys_nice+ep target/release/dimrs-bts
```

Without permission, the log contains `real-time scheduling is not available` and the cell runs with normal scheduling.

## Logging

`log.level` sets the log level. The default is `info`, and `debug` gives more detail. `--log-level` replaces the value in the file. When the `RUST_LOG` environment variable is set, it takes precedence over both.

## State database

The database stores subscribers, registrations, texts and call history. It is `state/iden.sqlite` in the working directory, and `--state-db` changes the path. Only one process can use a database at a time.

The message log and the events are not stored, so they are empty after a restart.

## Capture

The base station can record raw radio samples when an event occurs. Capture is off by default. To enable it, add a trigger, for example `triggers: [random_access]`.

These settings are under `capture`:

| Setting | Default | Description |
|---|---|---|
| `triggers` | `[]` | Lists the events that start a recording. |
| `dir` | `captures/bts` | Sets the output directory. |
| `max_files` | `200` | Limits the number of files in the directory. |
| `max_bytes` | `1073741824` | Limits the total size of the files, in bytes. |

When either limit is reached, recording pauses until files are deleted or the limit is increased.
