<script lang="ts">
import { MAX_INDIVIDUAL_ID, DEFAULT_NETWORK_TALKER_ID, RECORD_LIST_PAGE_SIZE } from './constants';
import {onMount,untrack} from 'svelte';
import {client} from './client';
import {RecordKind,DispatchState,RegistrationService,RegistrationState,type DispatchCall,type Registration,type Phone,type Subscriber} from './gen/operations_pb';
import {href,rememberView,recalledView,type Query} from './navigation';
import Pager from './Pager.svelte';
import {recordHref} from './records';
import {timestamp,label} from './format';
import IdentityLink from './IdentityLink.svelte';
import TalkgroupMicrophone from './TalkgroupMicrophone.svelte';
import TalkgroupListener from './TalkgroupListener.svelte';
const REFRESH_INTERVAL_MS=3000;
let {group,network,query,connected,running,phones,subscribers}:{group:number;network:string;query:Query;connected:boolean;running:boolean;phones:Phone[];subscribers:Subscriber[]}=$props();
let members=$state<Registration[]>([]),calls=$state<DispatchCall[]>([]),error=$state(''),active=$state(false),loading=$state(false),total=$state(0n);
let next=$state<bigint|undefined>(),talker=$state(DEFAULT_NETWORK_TALKER_ID),generation=0;
let viewKey='';
function save(){if(viewKey)rememberView(viewKey,{calls,members,next,current});}
let current=$state<DispatchCall>();
async function load(){
 if(loading)return;loading=true;const version=++generation;
 try{
  const [history,registrations,activity]=await Promise.all([client.listRecords({kind:RecordKind.DISPATCH,groupId:group,network,limit:RECORD_LIST_PAGE_SIZE,beforeId:/^\d+$/.test(query.before||'')?BigInt(query.before):undefined}),client.listRegistrations({}),Promise.all([DispatchState.GRANTED,DispatchState.PAGING,DispatchState.QUEUED].map(state=>client.listRecords({kind:RecordKind.DISPATCH,groupId:group,network,state,limit:1})))]);
  if(version!==generation)return;
  calls=history.dispatch;next=history.nextBeforeId;total=history.totalMatches;current=activity.find(page=>page.dispatch.length)?.dispatch[0];
  members=registrations.registrations.filter(member=>member.network===network&&member.service===RegistrationService.DISPATCH&&member.state===RegistrationState.REGISTERED&&member.groupIds.includes(group));error='';
 }catch(e){if(version===generation)error=String(e);}finally{if(version===generation)loading=false;}
}
$effect(()=>{group;network;query.before;untrack(()=>{
 save();generation++;loading=false;viewKey=`group:${network}/${group}/${query.before||''}`;
 const cached=recalledView<{calls:DispatchCall[];members:Registration[];next?:bigint;current?:DispatchCall}>(viewKey);
 calls=cached?.calls||[];members=cached?.members||[];next=cached?.next;current=cached?.current;
 void load();
});});
onMount(()=>{window.addEventListener('pagehide',save);const timer=setInterval(()=>{if(connected)void load();},REFRESH_INTERVAL_MS);return()=>{window.removeEventListener('pagehide',save);save();generation++;clearInterval(timer);};});
</script>
{#if error}<p class="alert bad" role="alert">{error}</p>{/if}
<h2>Talkgroup {group}</h2><p>Network {network || 'not specified'}</p>
{#if !network}<p class="note">Open a talkgroup from its network’s PTT history to select a network.</p>{:else}
<section class="panel"><h2>Talkgroup audio</h2><TalkgroupListener {network} groupId={group} muted={active} available={connected&&running}/><TalkgroupMicrophone {network} groupId={group} talkerId={talker} idle={!loading} available={connected&&running&&members.length>0&&Number.isInteger(talker)&&talker>0&&talker<=MAX_INDIVIDUAL_ID} onupdate={()=>void load()} onactivechange={value=>active=value}/><details><summary>Advanced signaling</summary><label>Network talker ID<input type="number" min="1" max={MAX_INDIVIDUAL_ID} step="1" bind:value={talker} disabled={active}/></label><p class="muted">IDs are decimal. Use a network source distinct from the listening handset.</p></details></section>
<h2>Current transmission</h2>{#if current}<p><a href={recordHref(RecordKind.DISPATCH,current.id)}>PTT call #{current.id.toString()}</a> · {label(DispatchState[current.state])} · Talker {current.currentTalkerId??current.talkerId}</p><p>{current.detail}</p>{:else}<p>No active transmission.</p>{/if}
<h2>Registered members</h2><p class="muted">Saved registrations show group membership. They do not confirm that a handset is currently listening or reachable.</p>
<div class="table-scroll"><table><thead><tr><th>Member</th><th>Individual ID</th><th>Registration</th></tr></thead><tbody>{#each members as member}<tr><td><IdentityLink value={member.imsi} {phones} {subscribers}/></td><td>{member.individualId}</td><td>{timestamp(member.unixMs)}</td></tr>{:else}<tr><td colspan="3">No registered members in this group.</td></tr>{/each}</tbody></table></div>
<h2>PTT history</h2><div class="table-scroll"><table><thead><tr><th>Call</th><th>Status</th><th>Talker</th><th>Updated</th></tr></thead><tbody>{#each calls as call}<tr><td><a href={recordHref(RecordKind.DISPATCH,call.id)}>PTT #{call.id.toString()}</a></td><td>{label(DispatchState[call.state])}<br/>{call.detail}</td><td>{call.currentTalkerId??call.talkerId}</td><td>{timestamp(call.updatedUnixMs)}</td></tr>{:else}<tr><td colspan="4">No matching PTT calls.</td></tr>{/each}</tbody></table></div><Pager screen="talkgroups" id={group} {query} next={next} total={total} count={calls.length}/>
<a href={href('dispatch',undefined,{group:String(group),network})}>Open filtered PTT history</a>
{/if}
