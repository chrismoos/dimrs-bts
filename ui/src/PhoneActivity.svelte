<script lang="ts">
import {onMount,untrack} from 'svelte';
import {client} from './client';
import {RecordKind,Direction,type Phone,type Subscriber,type CallRecord,type SmsMessage,type DispatchCall,type L3Message,type Event} from './gen/operations_pb';
import {href} from './navigation';
import {recordHref,stateLabel} from './records';
import {timestamp} from './format';
import IdentityLink from './IdentityLink.svelte';
const REFRESH_INTERVAL_MS=4000;
const RECENT_ACTIVITY_LIMIT=5;
let {phone,phones,subscribers,connected}:{phone:Phone;phones:Phone[];subscribers:Subscriber[];connected:boolean}=$props();
let calls=$state<CallRecord[]>([]),sms=$state<SmsMessage[]>([]),dispatch=$state<DispatchCall[]>([]),uplink=$state<L3Message>(),events=$state<Event[]>([]),error=$state(''),loading=false,generation=0;
let loadedPhone:bigint|undefined;
async function load(){
 if(loading)return;loading=true;const version=++generation;
 try{
  const [callPage,smsPage,groupPage,messages,eventPage]=await Promise.all([
   client.listRecords({kind:RecordKind.CALL,phoneId:phone.id,limit:RECENT_ACTIVITY_LIMIT}),client.listRecords({kind:RecordKind.SMS,phoneId:phone.id,limit:RECENT_ACTIVITY_LIMIT}),client.listRecords({kind:RecordKind.DISPATCH,phoneId:phone.id,limit:RECENT_ACTIVITY_LIMIT}),
   client.listMessages({phoneId:phone.id,direction:Direction.UPLINK,limit:1}),client.listEvents({phoneId:phone.id,limit:RECENT_ACTIVITY_LIMIT}),
  ]);
  if(version!==generation)return;
  calls=callPage.calls;sms=smsPage.sms;dispatch=groupPage.dispatch;uplink=messages.messages[0];events=eventPage.events;error='';
 }catch(e){if(version===generation)error=String(e);}finally{if(version===generation)loading=false;}
}
$effect(()=>{const id=phone.id;untrack(()=>{if(id===loadedPhone)return;loadedPhone=id;generation++;loading=false;calls=[];sms=[];dispatch=[];uplink=undefined;events=[];void load();});});
onMount(()=>{const timer=setInterval(()=>{if(connected)void load();},REFRESH_INTERVAL_MS);return()=>{generation++;clearInterval(timer);};});
</script>
<section aria-label="Phone activity"><h2>Handset activity</h2>
{#if error}<p class="alert bad" role="alert">Activity could not be loaded: {error}</p>{/if}
<dl class="details"><dt>Last message from phone</dt><dd>{#if uplink}<a href={href('messages',uplink.id)}>{uplink.name}</a> · {timestamp(uplink.unixMs,true)}{:else}No messages received from this phone.{/if}</dd></dl>
<h2>Recent calls and paging results</h2><div class="table-scroll"><table><thead><tr><th>Call</th><th>Other number</th><th>Latest result</th><th>Updated</th></tr></thead><tbody>{#each calls as call}<tr><td><a href={recordHref(RecordKind.CALL,call.id)}>Call #{call.id.toString()}</a></td><td><IdentityLink value={call.mobileOriginated?call.calledNumber:call.callerNumber} number {phones} {subscribers}/></td><td>{stateLabel(RecordKind.CALL,call.state)}<br/>{call.detail}</td><td>{timestamp(call.updatedUnixMs)}</td></tr>{:else}<tr><td colspan="4">No associated call or paging results.</td></tr>{/each}</tbody></table></div>
<h2>Recent SMS delivery</h2><ul>{#each sms as message}<li><a href={recordHref(RecordKind.SMS,message.id)}>SMS #{message.id.toString()}</a> · {stateLabel(RecordKind.SMS,message.state)} · {message.detail} · {timestamp(message.updatedUnixMs)}</li>{:else}<li>No outgoing messages for this phone.</li>{/each}</ul>
<h2>Recent PTT activity</h2><ul>{#each dispatch as call}<li><a href={recordHref(RecordKind.DISPATCH,call.id)}>PTT #{call.id.toString()}</a> · <a href={href('talkgroups',call.groupId,{network:call.network})}>Group {call.groupId}</a> · {stateLabel(RecordKind.DISPATCH,call.state)} · {call.detail}</li>{:else}<li>No PTT sessions associated with this phone.</li>{/each}</ul>
<h2>Recent phone events</h2><ul>{#each events as event}<li><time>{timestamp(event.unixMs,true)}</time> · {event.message}</li>{:else}<li>No events linked to this phone.</li>{/each}</ul><a href={href('events',undefined,{phone:String(phone.id)})}>All events for this phone</a>
</section>
