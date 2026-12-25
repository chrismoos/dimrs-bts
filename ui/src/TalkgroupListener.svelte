<script lang="ts">
import {onDestroy,untrack} from 'svelte';
import { create } from '@bufbuild/protobuf';
import { ListenDispatchRequestSchema } from './gen/operations_pb';
import { listenToDispatch } from './live';
import {PCM_SAMPLE_RATE_HZ, PCM_CHANNELS, PCM_BYTES_PER_SAMPLE, PCM_SIGNED_SCALE} from '../public/audio-format.js';
const MAX_PLAYBACK_BUFFER_SECONDS=0.25;
const PLAYBACK_LEAD_SECONDS=0.06;
const SPEECH_IDLE_DELAY_MS=400;
let {network,groupId,available,muted=false}:{network:string;groupId:number;available:boolean;muted?:boolean}=$props();
let active=$state(false),status=$state(''),error=$state(''),volume=$state(0.8),dropped=$state(0n);
let context:AudioContext|undefined,gain:GainNode|undefined,unsubscribe:(()=>void)|undefined;
let generation=0,nextTime=0,quiet:ReturnType<typeof setTimeout>|undefined;
const sources=new Set<AudioBufferSourceNode>();
function clearAudio(){for(const source of sources){try{source.stop();}catch{}}sources.clear();nextTime=0;}
function stop(reason='Listening stopped'){
 generation++;active=false;unsubscribe?.();unsubscribe=undefined;
 if(quiet)clearTimeout(quiet);quiet=undefined;
 clearAudio();const previous=context;context=undefined;gain=undefined;
 if(previous)void previous.close().catch(()=>{});
 status=reason;
}
async function listen(){
 if(active||!available)return;
 const version=++generation;active=true;error='';status='Connecting audio…';dropped=0n;
 try{
  const audio=new AudioContext();context=audio;
  gain=audio.createGain();gain.gain.value=muted?0:volume;gain.connect(audio.destination);
  await audio.resume();
  if(version!==generation)return;
  unsubscribe=listenToDispatch(create(ListenDispatchRequestSchema,{network,groupId}),event=>{
   try {
   if(event.case==='listenError')throw new Error(event.value);
   if(event.case!=='audio')return;
   const chunk=event.value;
   if(version!==generation)return;
   dropped=chunk.droppedChunks;
   if(!chunk.pcmS16le.length){status='Listening — waiting for speech';return;}
   if(chunk.sampleRateHz!==PCM_SAMPLE_RATE_HZ||chunk.pcmS16le.length%PCM_BYTES_PER_SAMPLE)throw new Error('Unsupported talkgroup audio format');
   if(audio.state!=='running')throw new Error('Speaker audio paused. Press Listen to resume.');
   const buffer=audio.createBuffer(PCM_CHANNELS,chunk.pcmS16le.length/PCM_BYTES_PER_SAMPLE,chunk.sampleRateHz);
   const pcm=buffer.getChannelData(0),view=new DataView(chunk.pcmS16le.buffer,chunk.pcmS16le.byteOffset,chunk.pcmS16le.byteLength);
   for(let i=0;i<pcm.length;i++)pcm[i]=view.getInt16(i*PCM_BYTES_PER_SAMPLE,true)/PCM_SIGNED_SCALE;
   if(nextTime>audio.currentTime+MAX_PLAYBACK_BUFFER_SECONDS){clearAudio();}
   if(nextTime<audio.currentTime)nextTime=audio.currentTime+PLAYBACK_LEAD_SECONDS;
   const source=audio.createBufferSource();source.buffer=buffer;source.connect(gain!);
   sources.add(source);source.onended=()=>sources.delete(source);
   source.start(nextTime);nextTime+=buffer.duration;
   status=`Receiving talker ${chunk.talkerId}`;
   if(quiet)clearTimeout(quiet);
   quiet=setTimeout(()=>{if(version===generation)status='Listening — waiting for speech';},SPEECH_IDLE_DELAY_MS);
   }catch(e){if(version===generation){stop();error=String(e);}}
  });
 }catch(e){if(version===generation){stop();error=String(e);}}
}
$effect(()=>{network;groupId;available;untrack(()=>{if(active)stop(available?'Listening stopped: the talkgroup or network changed':'Listening stopped: the cell is unavailable');});});
$effect(()=>{if(gain)gain.gain.value=muted?0:volume;});
onDestroy(stop);
</script>
<div class="microphone-panel">
 <h3>Listen to talkgroup</h3>
 <p>Play live talkgroup speech through your speakers. Uses the experimental voice decoder.</p>
 <div class="actions">
  {#if active}<button onclick={()=>stop()}>Stop listening</button>{:else}<button class="primary" disabled={!available} onclick={listen}>Listen</button>{/if}
  <label>Speaker volume <input aria-label="Speaker volume" type="range" min="0" max="1" step="0.05" bind:value={volume}/></label>
 </div>
 <p role="status">{active&&muted?'Speakers muted while transmitting from this page':status}</p>
 {#if dropped>0n}<p class="muted">Skipped {dropped.toString()} audio chunks to stay live.</p>{/if}
 {#if error}<p class="alert bad" role="alert">{error}</p>{/if}
</div>
