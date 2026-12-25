<script lang="ts">
import {RECORD_PAGE_SIZE} from './constants';
import {onMount,untrack} from 'svelte';
import {client} from './client';
import {CallState,DispatchState,RecordKind,type RecordDetail,type Subscriber} from './gen/operations_pb';
import {href,rememberView,recalledView} from './navigation';
import {phoneLabel,timestamp} from './format';
import {recordHref,recordName,stateLabel} from './records';
import CopyValue from './CopyValue.svelte';
import MediaDiagnostics from './MediaDiagnostics.svelte';
import IdentityLink from './IdentityLink.svelte';
const REFRESH_CHECK_INTERVAL_MS=1000;
const MIN_REFRESH_INTERVAL_MS=2000;
let {kind,id,subscribers,connected}:{kind:RecordKind;id:bigint;subscribers:Subscriber[];connected:boolean}=$props();
let detail=$state<RecordDetail>();
let error=$state('');
let busy=$state(false);
let loading=$state(false);
let generation=0;
let lastRead=0;
let next=$state<bigint|undefined>();
let viewKey='';
function save(){if(viewKey&&detail)rememberView(viewKey,{detail,next});}
let current=$derived(detail?.call||detail?.sms||detail?.dispatch);
async function load(append=false){
 if(loading)return;loading=true;const version=++generation;const key=`${kind}/${id}`;
 try{const result=await client.getRecord({kind,id,limit:RECORD_PAGE_SIZE,beforeActivityId:append?next:undefined});
 if(version!==generation||key!==`${kind}/${id}`)return;
 if(append&&detail)result.activity=[...detail.activity,...result.activity];
 else if(detail&&detail.activity.length){
  const newest=new Set(result.activity.map(entry=>entry.id));
  const retained=detail.activity.filter(entry=>!newest.has(entry.id));
  if(retained.length){result.activity=[...result.activity,...retained];result.nextBeforeActivityId=next;}
 }
 detail=result;next=result.nextBeforeActivityId;lastRead=Date.now();error='';
 }catch(e){if(version===generation)error=String(e);}finally{if(version===generation)loading=false;}
}
$effect(()=>{kind;id;untrack(()=>{
 save();generation++;loading=false;viewKey=`record:${kind}/${id}`;
 const cached=recalledView<{detail:RecordDetail;next?:bigint}>(viewKey);
 detail=cached?.detail;next=cached?.next;
 void load();
});});
onMount(()=>{window.addEventListener('pagehide',save);const timer=setInterval(()=>{if(connected&&Date.now()-lastRead>MIN_REFRESH_INTERVAL_MS)void load();},REFRESH_CHECK_INTERVAL_MS);return()=>{window.removeEventListener('pagehide',save);save();clearInterval(timer);generation++;};});
async function end(){busy=true;try{if(kind===RecordKind.CALL)await client.endCall({id});else await client.endDispatch({id});await load();}catch(e){error=String(e);}finally{busy=false;}}
</script>
{#if error}<p class="alert bad" role="alert">{error}</p>{/if}
{#if detail}
<div class="record-summary">{#if current}<p class="record-state">{stateLabel(kind,current.state)}</p><p>{current.detail}</p>{/if}</div>
<dl class="details">
{#if detail.call}<dt>Handset</dt><dd><IdentityLink value={detail.call.recipientImsi} phones={detail.phones} {subscribers}/></dd><dt>Direction</dt><dd>{detail.call.mobileOriginated?'Outgoing from handset':'Incoming to handset'}</dd><dt>Caller</dt><dd><IdentityLink value={detail.call.callerNumber} number phones={detail.phones} {subscribers}/></dd><dt>Called number</dt><dd><IdentityLink value={detail.call.calledNumber} number phones={detail.phones} {subscribers}/></dd>{/if}
{#if detail.sms}<dt>Recipient</dt><dd><IdentityLink value={detail.sms.recipientImsi} phones={detail.phones} {subscribers}/></dd><dt>Sender</dt><dd>{detail.sms.sender}</dd><dt>Text</dt><dd class="sms-text">{detail.sms.text}</dd><dt>Delivery attempts</dt><dd>{detail.sms.attempts}</dd>{/if}
{#if detail.incomingSms}<dt>Sender</dt><dd><IdentityLink value={detail.incomingSms.senderImsi} phones={detail.phones} {subscribers}/></dd><dt>Destination</dt><dd><IdentityLink value={detail.incomingSms.destination} number phones={detail.phones} {subscribers}/></dd><dt>Text</dt><dd class="sms-text">{detail.incomingSms.text}</dd><dt>Acceptance</dt><dd>{detail.incomingSms.detail}{#if detail.incomingSms.rpCause!==undefined} · RP-ERROR {detail.incomingSms.rpCause}{/if}</dd><dt>Received</dt><dd>{timestamp(detail.incomingSms.createdUnixMs,true)}</dd>{/if}
{#if detail.dispatch}<dt>Talkgroup</dt><dd><a href={href('talkgroups',detail.dispatch.groupId,{network:detail.dispatch.network})}>Group {detail.dispatch.groupId}</a></dd><dt>Talker</dt><dd>{detail.dispatch.currentTalkerId??detail.dispatch.talkerId}</dd><dt>Responding member</dt><dd>{detail.dispatch.respondingIndividualId??'No paging response recorded'}</dd><dt>Traffic channel</dt><dd>{detail.dispatch.channelIdentifier===undefined?'Not granted':`0x${detail.dispatch.channelIdentifier.toString(16).toUpperCase()}`}</dd>{/if}
{#if current}<dt>Created</dt><dd>{timestamp(current.createdUnixMs,true)}</dd><dt>Updated</dt><dd>{timestamp(current.updatedUnixMs,true)}</dd>{/if}
</dl>
<div class="toolbar">
{#if detail.call&&![CallState.ENDED,CallState.FAILED].includes(detail.call.state)}<button disabled={!connected||busy||detail.call.cancellationRequested} onclick={end}>End call {id.toString()}</button>{/if}
{#if detail.dispatch&&![DispatchState.ENDED,DispatchState.FAILED].includes(detail.dispatch.state)}<button disabled={!connected||busy||detail.dispatch.cancellationRequested} onclick={end}>End dispatch {id.toString()}</button>{/if}
{#each detail.links as link}<a href={recordHref(link.kind,link.id)}>{link.label} · {recordName(link.kind)} #{link.id.toString()}</a>{/each}
</div>
{#if kind===RecordKind.CALL||kind===RecordKind.DISPATCH}<MediaDiagnostics samples={detail.media}/>{/if}
<h2>Timeline</h2>{#if !detail.historyComplete}<p class="note">Earlier transitions were not recorded. Historical snapshots are labeled below.</p>{/if}<ol class="timeline">{#each detail.activity as entry (entry.id)}<li><time>{timestamp(entry.unixMs,true)}</time><strong>{stateLabel(kind,entry.state)}</strong>{#if entry.historical}<span class="badge warning">Historical snapshot</span>{/if}<p>{entry.detail}</p>{#if entry.runId}<a href={href('events',undefined,{run:entry.runId})}>Events from this run</a>{/if}</li>{:else}<li>No state changes recorded.</li>{/each}</ol>{#if next}<button disabled={loading} onclick={()=>load(true)}>Older transitions</button>{/if}
<h2>Related activity</h2><div class="toolbar">{#each detail.phones as phone}<a href={href('phones',phone.id)}>{phoneLabel(phone,subscribers)}</a>{/each}{#if detail.sessions.length}<a href={href('messages',undefined,{recordKind:String(kind),record:String(id)})}>All L3 messages for this record</a>{/if}</div>
{#if !detail.sessions.length}<p class="note">No radio session association was recorded. Phone history is available separately.</p>{:else}<ul class="session-links">{#each detail.sessions as scope}<li><a href={href('sessions',undefined,{session:scope.sessionId,run:scope.runId})}>{scope.role} · {timestamp(scope.firstUnixMs,true)}</a><small class="mono">{scope.sessionId}</small></li>{/each}</ul>{/if}
<details><summary>Record details</summary><dl class="details"><dt>Record ID</dt><dd><CopyValue value={String(id)} name="record ID"/></dd>{#if current}<dt>Network</dt><dd>{current.network}</dd>{/if}</dl></details>
{:else if !error}<p role="status">Loading record…</p>{/if}
