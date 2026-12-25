# Push-to-talk

Push-to-talk lets phones in the same talkgroup talk to each other. A phone joins its talkgroups when it registers.

`registration.group_ids` sets at most two talkgroups for every phone, and the default is talkgroup 1. `dispatch.forward_speech` forwards speech from one handset to the others:

```yaml
registration:
  group_ids: [1]
dispatch:
  forward_speech: true
```

Speech forwarding is experimental. It is disabled when `forward_speech` is omitted, and the example configurations enable it.

## Console audio

The console can listen and talk to a talkgroup while the cell is running. Open the **PTT** page and select a registered talkgroup.

- Select **Listen** to play the speech from the talkgroup in the browser.
- Select **Speak to talkgroup** to talk. Wait until the console shows **Speak now**, which appears after a handset answers.
- Select **Stop microphone** to finish. Leaving the page also ends the transmission.
- Select **Play test WAV** to send a test recording instead of the microphone.

The browser allows microphone access only on localhost or over HTTPS. The transmission ends after five seconds without audio. The console can talk to handsets even when `forward_speech` is `false`.

## Hub talkgroups

A hub links talkgroups between sites. To connect a local talkgroup to a hub group:

1. Open the **Hub groups** page.
2. Enter the hub endpoint and the site credential, and select **Save and connect**.
3. Map the local talkgroup to a hub group.

The credential is stored in the state database. The console does not show it again.
