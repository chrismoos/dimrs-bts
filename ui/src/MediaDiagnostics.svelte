<script lang="ts">
import {MILLISECONDS_PER_SECOND} from './constants';
import type {MediaDiagnostics} from './gen/operations_pb';
import {timestamp} from './format';
import CopyValue from './CopyValue.svelte';
let {samples}:{samples:MediaDiagnostics[]}=$props();
</script>
<section aria-label="SIP audio diagnostics"><h2>SIP audio diagnostics</h2>
{#each samples as sample}
<p>Last measured {timestamp(sample.sampledUnixMs,true)}. Saved samples are retained after the call ends and may precede its final packets.</p>
<dl class="details"><dt>RTP from SIP peer</dt><dd>{sample.rtpRxPackets.toLocaleString()} received · {sample.rtpRxDroppedPackets.toLocaleString()} dropped</dd><dt>RTP to SIP peer</dt><dd>{sample.rtpTxPackets.toLocaleString()} sent · {sample.rtpTxSilencePackets.toLocaleString()} silence packets</dd><dt>Receive continuity</dt><dd>{sample.rtpMissingPackets.toLocaleString()} missing · {sample.rtpLateOrDuplicatePackets.toLocaleString()} late or duplicate</dd><dt>Speech toward handset</dt><dd>{sample.gatewayVoiceFrames.toLocaleString()} frames generated · {sample.gatewaySilenceFrames.toLocaleString()} silence frames</dd><dt>Decode results</dt><dd>{sample.decodeFailures.toLocaleString()} failures · {sample.erasureFrames.toLocaleString()} erasures</dd><dt>Media idle at sample</dt><dd>{(Number(sample.idleMs)/MILLISECONDS_PER_SECOND).toFixed(2)} seconds</dd><dt>Codec</dt><dd>{sample.codec.toUpperCase()}</dd></dl>
<details><summary>Media endpoints and session</summary><dl class="details"><dt>Local RTP</dt><dd>{sample.localAddress||'Not bound'}</dd><dt>Remote RTP</dt><dd>{sample.remoteAddress||'Not negotiated'}</dd><dt>SIP session</dt><dd><CopyValue value={sample.sessionId} name="SIP session ID"/></dd><dt>Run</dt><dd><CopyValue value={sample.runId} name="media run ID"/></dd><dt>Duration at sample</dt><dd>{(Number(sample.durationMs)/MILLISECONDS_PER_SECOND).toFixed(2)} seconds</dd></dl></details>
{:else}<p class="muted">No SIP media measurements recorded for this call. Local calls and browser/test audio do not use SIP RTP.</p>{/each}
<p class="note">RTP receipt and generated speech frames do not confirm that a handset played the audio.</p>
</section>
