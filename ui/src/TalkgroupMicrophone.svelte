<script lang="ts">
import { create } from '@bufbuild/protobuf';
import { DispatchAudioRequestSchema } from './gen/operations_pb';
import { uploadDispatchAudio } from './live';
import { onDestroy } from 'svelte';
import { client } from './client';
import { Microphone } from './microphone';
import { loadTestWav } from './testWav';
import { AUDIO_CHUNK_BYTES, AUDIO_CHUNK_SAMPLES, AUDIO_CHUNK_DURATION_MS, PCM_BYTES_PER_SAMPLE, PCM_SIGNED_SCALE } from '../public/audio-format.js';
import { DispatchState } from './gen/operations_pb';
const END_DISPATCH_TIMEOUT_MS=2000;
const AUDIO_UPLOAD_TIMEOUT_MS=800;
const BEGIN_DISPATCH_TIMEOUT_MS=3000;
const DISPATCH_STATUS_TIMEOUT_MS=1500;
const DISPATCH_POLL_INTERVAL_MS=200;
const DISPATCH_WAIT_TIMEOUT_MS=25000;
const UNTIL_ENDED_MS=0;
const WAV_DRAIN_DELAY_MS=300;
const LEVEL_METER_GAIN=6;

let { network, groupId, talkerId, available, idle = true, onupdate, onactivechange }: {
  network: string; groupId: number; talkerId: number; available: boolean; idle?: boolean; onupdate: () => void; onactivechange: (active: boolean) => void;
} = $props();
let active = $state(false);
let source = $state<'microphone'|'wav'>('microphone');
let status = $state('');
let error = $state('');
let level = $state(0);
let dropped = $state(0);
let microphone: Microphone | undefined;
let dispatchId: bigint | undefined;
let generation = 0;
let speaking = false;
let uploading = false;
let sequence = 0n;
let abort: AbortController | undefined;

async function stop() {
  generation++;
  active = false; onactivechange(false); speaking = false; level = 0;
  microphone?.stop(); microphone = undefined;
  abort?.abort();
  const id = dispatchId; dispatchId = undefined;
  if (id !== undefined) {
    try { await client.endDispatch({id}, {timeoutMs: END_DISPATCH_TIMEOUT_MS}); }
    catch (e) { error = `Audio stopped. Dispatch cancellation failed: ${String(e)}`; }
  }
  onupdate();
}

async function start(input: 'microphone'|'wav' = 'microphone') {
  if (active || !available) return;
  const current = ++generation;
  source = input;
  active = true; onactivechange(true); error = ''; status = input==='wav'?'Loading test WAV…':'Allow microphone access…'; dropped = 0;
  uploading = false; sequence = 0n;
  const mic = input==='microphone'?new Microphone():undefined; microphone = mic;
  const controller = new AbortController(); abort = controller;
  let pending: Uint8Array | undefined;
  let wav: Uint8Array | undefined;
  async function upload() {
    uploading = true;
    try {
      while (current === generation && speaking && pending && dispatchId !== undefined) {
        const pcm = pending; pending = undefined;
        await uploadDispatchAudio(create(DispatchAudioRequestSchema, {dispatchId, sequence, pcmS16le:pcm}), controller.signal, AUDIO_UPLOAD_TIMEOUT_MS);
        if (current !== generation) return;
        sequence++;
      }
    } catch (e) {
      if (current === generation) { error=String(e); status='Transmission stopped'; await stop(); }
    } finally { if (current === generation) uploading=false; }
  }
  async function playWav(pcm: Uint8Array) {
    const started=performance.now();
    try {
      for (let at=0;at<pcm.length;at+=AUDIO_CHUNK_BYTES) {
        if (current!==generation || dispatchId===undefined) return;
        const chunk=new Uint8Array(AUDIO_CHUNK_BYTES); chunk.set(pcm.subarray(at,at+AUDIO_CHUNK_BYTES));
        const view=new DataView(chunk.buffer);
        let energy=0;
        for(let i=0;i<chunk.length;i+=PCM_BYTES_PER_SAMPLE)energy+=(view.getInt16(i,true)/PCM_SIGNED_SCALE)**2;
        level=Math.min(1,Math.sqrt(energy/AUDIO_CHUNK_SAMPLES)*LEVEL_METER_GAIN);
        await uploadDispatchAudio(create(DispatchAudioRequestSchema, {dispatchId, sequence, pcmS16le:chunk}), controller.signal, AUDIO_UPLOAD_TIMEOUT_MS);
        if(current!==generation)return;
        sequence++;
        await new Promise(resolve=>setTimeout(resolve,Math.max(0,started+(at/AUDIO_CHUNK_BYTES+1)*AUDIO_CHUNK_DURATION_MS-performance.now())));
      }
      await new Promise(resolve=>setTimeout(resolve,WAV_DRAIN_DELAY_MS));
      if(current===generation){status='Test WAV complete';await stop();}
    } catch(e) {
      if(current===generation){error=String(e);status='Test WAV stopped';await stop();}
    }
  }
  try {
    if(input==='wav') wav=await loadTestWav(controller.signal);
    else await mic?.open((pcm, rms) => {
      if (current !== generation || !speaking || dispatchId === undefined) return;
      level = Math.min(1, rms * LEVEL_METER_GAIN);
      if (pending) dropped++;
      pending = pcm;
      if (!uploading) void upload();
    });
    if (current !== generation) return;
    const call = await client.beginDispatchSpeech({network, groupId, talkerId, durationMs: UNTIL_ENDED_MS,
      requestId: globalThis.crypto.randomUUID()}, {signal:controller.signal, timeoutMs:BEGIN_DISPATCH_TIMEOUT_MS});
    if (current !== generation) {
      await client.endDispatch({id:call.id}, {timeoutMs:END_DISPATCH_TIMEOUT_MS}); return;
    }
    dispatchId = call.id; status = 'Paging talkgroup. Wait for the handset…'; onupdate();
    const deadline = Date.now() + DISPATCH_WAIT_TIMEOUT_MS;
    while (current === generation && (speaking || Date.now() < deadline)) {
      const state = await client.getDispatch({id:call.id}, {signal:controller.signal, timeoutMs:DISPATCH_STATUS_TIMEOUT_MS});
      if (state.state === DispatchState.FAILED || state.state === DispatchState.ENDED) {
        status = state.detail; await stop(); return;
      }
      if (state.state === DispatchState.GRANTED && !state.cancellationRequested) {
        if (state.currentTalkerId !== talkerId) {
          status = 'Another talker has the floor'; await stop(); return;
        }
        if (!speaking) {
          speaking = true;
          if(wav) void playWav(wav);
        }
        status = input==='wav'?'Playing test WAV through the live encoder…':'Speak now — microphone is transmitting';
      }
      await new Promise(resolve => setTimeout(resolve, DISPATCH_POLL_INTERVAL_MS));
    }
    if (current === generation) { status = 'The talkgroup did not answer'; await stop(); }
  } catch (e) {
    if (current !== generation) return;
    error = String(e); status = 'Transmission stopped'; await stop();
  }
}

$effect(() => { if (!available && active) { status = 'Connection or cell unavailable'; void stop(); } });
onDestroy(() => { void stop(); });
</script>

<div class="microphone-panel">
  <h3>Speak to talkgroup</h3>
  <p>Pages the selected talkgroup, then sends your microphone after a handset answers. Uses the experimental voice encoder. Play test WAV sends the known speech recording without using your microphone.</p>
  <div class="toolbar">
    {#if active}<button class="danger" onclick={() => {status='Audio stopped'; void stop();}}>{source==='wav'?'Stop test audio':'Stop microphone'}</button>
    {:else}<button class="primary" disabled={!available||!idle} onclick={()=>start('microphone')}>Speak to talkgroup</button>
    <button disabled={!available||!idle} onclick={()=>start('wav')}>Play test WAV</button>{/if}
    <meter min="0" max="1" value={level} aria-label="Microphone level"></meter>
  </div>
  <p role="status">{status}</p>
  {#if dropped}<p class="muted">Dropped {dropped} microphone chunks to keep audio live.</p>{/if}
  {#if error}<p class="alert bad" role="alert">{error}</p>{/if}
</div>
