<script lang="ts">
import {onMount,untrack} from 'svelte';
import {client} from './client';
import {CallState,DispatchState,SmsState,RecordKind,type CallRecord,type DispatchCall,type SmsMessage,type Phone,type Subscriber} from './gen/operations_pb';
import {href} from './navigation';
import {recordHref,stateLabel} from './records';
import IdentityLink from './IdentityLink.svelte';
let {run,revision,connected,phones,subscribers}:{run:string;revision:bigint;connected:boolean;phones:Phone[];subscribers:Subscriber[]}=$props();
let calls=$state<CallRecord[]>([]),groups=$state<DispatchCall[]>([]),sms=$state<SmsMessage[]>([]),error=$state(''),loading=false,generation=0;
let loadedRun:string|undefined;
let loadedRevision:bigint|undefined;
let callCount=$state(0n),groupCount=$state(0n),smsCount=$state(0n);
const ACTIVITY_LIMIT=15;
const REFRESH_INTERVAL_MS=5000;
const callStates=[CallState.QUEUED,CallState.PAGING,CallState.SETUP,CallState.RINGING,CallState.CLEARING,CallState.CAPTURING,CallState.CONNECTED];
const groupStates=[DispatchState.QUEUED,DispatchState.PAGING,DispatchState.GRANTED];
const smsStates=[SmsState.QUEUED,SmsState.PAGING,SmsState.SENDING,SmsState.WAITING_REPORT];
async function load(){
 if(loading)return;loading=true;const version=++generation;loadedRevision=revision;
 try{
  const [callPage,groupPage,smsPage]=await Promise.all([
   client.listRecords({kind:RecordKind.CALL,states:callStates,limit:ACTIVITY_LIMIT}),
   client.listRecords({kind:RecordKind.DISPATCH,states:groupStates,limit:ACTIVITY_LIMIT}),
   client.listRecords({kind:RecordKind.SMS,states:smsStates,limit:ACTIVITY_LIMIT}),
  ]);
  if(version!==generation)return;
  calls=callPage.calls;groups=groupPage.dispatch;sms=smsPage.sms;
  callCount=callPage.totalMatches;groupCount=groupPage.totalMatches;smsCount=smsPage.totalMatches;error='';
 }catch(e){if(version===generation)error=String(e);}finally{if(version===generation)loading=false;}
}
$effect(()=>{const nextRun=run;const online=connected;untrack(()=>{if(!online||!nextRun||nextRun===loadedRun)return;loadedRun=nextRun;generation++;loading=false;void load();});});
onMount(()=>{const timer=setInterval(()=>{if(connected&&loadedRevision!==revision)void load();},REFRESH_INTERVAL_MS);return()=>{generation++;clearInterval(timer);};});
</script>
<section aria-label="Active operations">
{#if error}<p class="alert bad" role="alert">Activity could not be refreshed: {error}</p>{/if}
<div class="activity-grid"><section><h2>Active calls · {callCount.toString()}</h2><ul>{#each calls as call}<li><a href={recordHref(RecordKind.CALL,call.id)}>Call #{call.id.toString()}</a> · <IdentityLink value={call.recipientImsi} {phones} {subscribers}/> · {stateLabel(RecordKind.CALL,call.state)}<small>{call.detail}</small></li>{:else}<li>No active calls.</li>{/each}</ul><a href={href('calls')}>Call history</a></section>
<section><h2>Active PTT · {groupCount.toString()}</h2><ul>{#each groups as call}<li><a href={recordHref(RecordKind.DISPATCH,call.id)}>PTT #{call.id.toString()}</a> · <a href={href('talkgroups',call.groupId,{network:call.network})}>Group {call.groupId}</a> · {stateLabel(RecordKind.DISPATCH,call.state)}<small>{call.detail}</small></li>{:else}<li>No active group calls.</li>{/each}</ul><a href={href('dispatch')}>PTT history and controls</a></section>
<section><h2>Pending SMS · {smsCount.toString()}</h2><ul>{#each sms as message}<li><a href={recordHref(RecordKind.SMS,message.id)}>SMS #{message.id.toString()}</a> · <IdentityLink value={message.recipientImsi} {phones} {subscribers}/> · {stateLabel(RecordKind.SMS,message.state)}<small>{message.detail}</small></li>{:else}<li>No pending SMS.</li>{/each}</ul><a href={href('sms')}>SMS history</a></section></div>
<p class="muted">Shows up to 15 records in each activity list. Open history for all matching records. Disconnected console data may be stale.</p>
</section>
