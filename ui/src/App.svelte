<script lang="ts">
import { MILLISECONDS_PER_SECOND, MAX_INDIVIDUAL_ID, DEFAULT_NETWORK_TALKER_ID, RECORD_PAGE_SIZE, RECORD_LIST_PAGE_SIZE, RECORD_REFRESH_INTERVAL_MS } from './constants';
import { onMount, tick } from 'svelte';
import { afterNavigate, beforeNavigate, goto } from '$app/navigation';
import { Code, ConnectError } from '@connectrpc/connect';
import { readRoute, href, rememberView, recalledView, type Query } from './navigation';
import { timestamp, phoneLabel, label, identitySource } from './format';
import CopyValue from './CopyValue.svelte';
import FieldTable from './FieldTable.svelte';
import RecipientPicker from './RecipientPicker.svelte';
import HealthStrip from './HealthStrip.svelte';
import RecordDetailPage from './RecordDetailPage.svelte';
import RecordFilters from './RecordFilters.svelte';
import TalkgroupPage from './TalkgroupPage.svelte';
import HubTalkgroups from './HubTalkgroups.svelte';
import PhoneActivity from './PhoneActivity.svelte';
import ActiveOperations from './ActiveOperations.svelte';
import Pager from './Pager.svelte';
import IdentityLink from './IdentityLink.svelte';
import {recordKind,recordHref,recordQuery,recordName} from './records';
import { create } from '@bufbuild/protobuf';
import { connectConsole, onConsoleUpdate } from './live';
import { client } from './client';
import Metrics from './Metrics.svelte';
import Info from './Info.svelte';
import TalkgroupMicrophone from './TalkgroupMicrophone.svelte';
import TalkgroupListener from './TalkgroupListener.svelte';
import MessageTable from './MessageTable.svelte';
import { SnapshotSchema, SubscriberSchema, RecordKind, Lifecycle, ControlAction, IdentityKind, Direction, Integrity, EventLevel, RegistrationState, RegistrationService, PhoneActivity as PhoneActivityFilter, SmsState, CallState, DispatchState, type DispatchCall, type CallRecord, type SmsMessage, type Registration, type Snapshot, type Subscriber, type Phone, type PhoneList, type L3Message, type Event, type Metric } from './gen/operations_pb';
const MAX_SUBSCRIBER_NAME_CHARACTERS=128;
const MAX_IDENTITY_CHARACTERS=64;
const MAX_SUBSCRIBER_NUMBER_CHARACTERS=20;
const MAX_CALLER_NUMBER_CHARACTERS=21;
const MAX_NOTES_CHARACTERS=4096;
const MAX_SMS_TEXT_CHARACTERS=16000;
const sessionHelp='A BTS grouping for one channel assignment. A phone can have separate control and voice sessions. Session logs can include shared system information sent on that channel. A run is one start of the BTS.';
let snapshot: Snapshot = $state(create(SnapshotSchema));
let screen = $state('overview');
let recordId = $state<bigint | undefined>();
let action = $state('');
let connected = $state(false);
let error = $state('');
let connectionError = $state('');
let notice = $state('');
let busy = $state(false);
let subscribers = $state<Subscriber[]>([]);
let phones = $state<Phone[]>([]);
let registrations = $state<Registration[]>([]);
let smsMessages = $state<SmsMessage[]>([]);
let incomingSms = $state<import("./gen/operations_pb").IncomingSms[]>([]);
let smsRecipient = $state('');
let smsSender = $state('1000');
let smsText = $state('');
let smsRequestId = '';
let dispatchCalls = $state<DispatchCall[]>([]);
let dispatchNetwork = $state('');
let dispatchGroup = $state(1);
let dispatchTalker = $state(DEFAULT_NETWORK_TALKER_ID);
let dispatchSeconds = $state(3);
let dispatchRequestId = '';
let microphoneActive = $state(false);
let dispatchNetworks = $derived([...new Set(registrations.filter(r=>r.service===RegistrationService.DISPATCH && r.state===RegistrationState.REGISTERED).map(r=>r.network))]);
let dispatchGroups = $derived([...new Set(registrations.filter(r=>r.network===dispatchNetwork && r.service===RegistrationService.DISPATCH && r.state===RegistrationState.REGISTERED).flatMap(r=>r.groupIds))]);
$effect(()=>{if(dispatchGroups.length && !dispatchGroups.includes(dispatchGroup))dispatchGroup=dispatchGroups[0];});
let calls = $state<CallRecord[]>([]);
let callRecipient = $state('');
let callCaller = $state('1000');
let callRequestId = '';
let messages = $state<L3Message[]>([]);
let selectedMessage = $state<L3Message | undefined>();
let events = $state<Event[]>([]);
let messageTotal = $state(0n);
let eventTotal = $state(0n);
let recordTotal = $state(0n);
let incomingTotal = $state(0n);
let subscriberRows = $state<Subscriber[]>([]);
let activePhonePage = $state<PhoneList>();
let inactivePhonePage = $state<PhoneList>();
let phoneDetail = $state<Phone>();
const PHONE_ACTIVITY_REFRESH_MS = 60_000;
let directoryNext = $state<number | undefined>();
let directoryTotal = $state(0n);
let nextMessage = $state<bigint | undefined>();
let nextEvent = $state<bigint | undefined>();
let nextRecord = $state<bigint | undefined>();
let nextIncoming = $state<bigint | undefined>();
let messageText = $state('');
let messageDirection = $state('all');
let messagePhone = $state('all');
let protocol = $state('');
let fromTime = $state('');
let toTime = $state('');
let eventText = $state('');
let eventLevel = $state('all');
let draft: Subscriber = $state(create(SubscriberSchema));
let linkSubscriber = $state('');
let linkedPhoneId:bigint|undefined;
let routeQuery: Query = $state({});
const filtered = $derived(Object.values(routeQuery).some(Boolean));
let currentRoute = '';
let viewReady=false;
let messageChannel = $state('');
let messageSession = $state('');
let filterRun = $state('');
let hideBroadcasts = $state(true);
let eventComponent = $state('');
let minimumSeverity = $state(true);
let lastProbe=0;
let probing=false;
function journalQuery() {
 const q=routeQuery;
 return {limit:RECORD_LIST_PAGE_SIZE,phoneId:q.phone&&!['all','unassociated'].includes(q.phone)?BigInt(q.phone):undefined,
 unassociatedOnly:q.phone==='unassociated',direction:q.direction&&q.direction!=='all'?Number(q.direction):undefined,
text:q.search||'',protocol:q.protocol||'',
 sinceUnixMs:q.from?BigInt(new Date(q.from).getTime()):undefined,untilUnixMs:q.until?BigInt(new Date(q.until).getTime()):undefined,
 runId:q.run||'',sessionId:q.session||'',channel:q.channel||'',hideBroadcasts:q.broadcasts!=='show',recordKind:q.recordKind?Number(q.recordKind):RecordKind.UNSPECIFIED,recordId:q.record?BigInt(q.record):undefined};
}
function eventsQuery() {
 const q=routeQuery;
 return {limit:RECORD_PAGE_SIZE,text:q.search||'',level:q.severity&&q.severity!=='all'?Number(q.severity):undefined,component:q.component||'',runId:q.run||'',
 sinceUnixMs:q.from?BigInt(new Date(q.from).getTime()):undefined,untilUnixMs:q.until?BigInt(new Date(q.until).getTime()):undefined,
 minimumLevel:q.minimum!=='false',phoneId:q.phone&&q.phone!=='all'?BigInt(q.phone):undefined};
}

function presetEvents(search:string,severity='all',component='') {
 void goto(href('events',undefined,{...routeQuery,search,severity,component,minimum:'true'}));
}

let browseQuery = $state('');
type ViewMemory = { messages: L3Message[]; events: Event[]; nextMessage?: bigint; nextEvent?: bigint; scroll: number; calls?:CallRecord[]; sms?:SmsMessage[]; incoming?:typeof incomingSms; dispatch?:DispatchCall[]; nextRecord?:bigint; nextIncoming?:bigint };
function saveView() {
 if (currentRoute&&viewReady) rememberView(currentRoute, {messages, events, nextMessage, nextEvent, scroll:window.scrollY, calls,sms:smsMessages,incoming:incomingSms,dispatch:dispatchCalls,nextRecord,nextIncoming} satisfies ViewMemory);
}
function applyFilters() {
 const query = {...routeQuery, search: screen==='events'?eventText:messageText, direction:messageDirection, phone:messagePhone, protocol, from:fromTime, until:toTime, severity:eventLevel,run:filterRun,session:messageSession,channel:messageChannel,broadcasts:hideBroadcasts?'':'show',component:eventComponent,minimum:String(minimumSeverity),before:'',incomingBefore:''};
 const target = href(screen, recordId, query);
 if(new URL(target,location.origin).href===location.href)void refresh();else void goto(target);
}

let loading = $state(false);
let directoryLoaded = $state(false);
let revisionConflict = $state(false);
let requestVersion = 0;
const sections = [['overview','Overview'],['channels','Channels'],['phones','Phones'],['subscribers','Subscribers'],['sms','SMS'],['calls','Calls'],['dispatch','PTT'],['hub-talkgroups','Hub groups'],['events','Events'],['messages','Messages']];
const titles: Record<string,string> = {overview:'Overview',channels:'Channel pool',phones:'Phones',subscribers:'Subscribers',sms:'SMS delivery',calls:'Calls',dispatch:'PTT and talkgroups',events:'Events',messages:'L3 message log',sessions:'Session history',talkgroups:'Talkgroup','hub-talkgroups':'Hub talkgroups'};
let selectedSubscriber = $derived(subscribers.find(s => s.id === recordId));
let selectedPhone = $derived(phoneDetail?.id === recordId ? phoneDetail : undefined);
let title = $derived(recordId!==undefined&&['calls','sms','dispatch'].includes(screen)?`${recordName(recordKind(screen,routeQuery))} #${recordId}` : screen === 'subscribers' && action === 'new' ? 'Add subscriber' : screen === 'subscribers' && action === 'edit' ? 'Edit subscriber' : screen === 'messages' && selectedMessage ? selectedMessage.name : screen === 'phones' && selectedPhone ? phoneLabel(selectedPhone,subscribers) : titles[screen] || 'Overview');
const metric = (rows: Metric[], name: string) => rows.find(m => m.name === name);
const numeric = (rows: Metric[], name: string) => metric(rows,name)?.number;
const frequency = (name: string) => { const n = numeric(snapshot.cell,name); return n === undefined ? '—' : (n / 1e6).toFixed(4); };
const date = (n: bigint) => timestamp(n, ['events', 'messages', 'sessions'].includes(screen));
const hex = (bytes: Uint8Array) => Array.from(bytes, n => n.toString(16).toUpperCase().padStart(2,'0')).join(' ');
const rawLines = (bytes: Uint8Array) => Array.from({length: Math.ceil(bytes.length/16)},(_,i) => `${(i*16).toString(16).padStart(4,'0')}  ${hex(bytes.slice(i*16,i*16+16))}`).join('\n');
const bits = (bytes: Uint8Array) => Array.from(bytes,(n,i)=>`${String(i).padStart(3,'0')}  ${n.toString(16).toUpperCase().padStart(2,'0')}  ${n.toString(2).padStart(8,'0')}`).join('\n');
const identityLabel = (kind: IdentityKind) => kind === IdentityKind.OPAQUE ? 'Opaque IE' : kind === IdentityKind.INDIVIDUAL ? 'Individual ID' : IdentityKind[kind];
const phoneRegistrations = (phone: Phone) => registrations.filter(r => phone.identityKind === IdentityKind.IMSI ? r.imsi === phone.identity : r.sessionId === phone.sessionId);
function applyBrowse(){void goto(href(screen,undefined,{...routeQuery,search:browseQuery,offset:'',activeOffset:'',inactiveOffset:''}));}
const cursor=(name='before')=>/^\d+$/.test(routeQuery[name]||'')?BigInt(routeQuery[name]):undefined;
const registrationState = (r: Registration) => `${RegistrationService[r.service]} · ${RegistrationState[r.state]}`;
function parseRoute(url: URL, routeId: string, params: Record<string, string>) {
 const route = readRoute(url, routeId, params);
 screen = sections.some(([id]) => id === route.screen) || ['talkgroups','sessions'].includes(route.screen) ? route.screen : 'overview';
 recordId=route.id;action=route.action;routeQuery=route.query;currentRoute=url.pathname+url.search;
 messageText=routeQuery.search || '';eventText=routeQuery.search || '';messageDirection=routeQuery.direction || 'all';
 messagePhone=routeQuery.phone || 'all';protocol=routeQuery.protocol || '';
 fromTime=routeQuery.from || '';toTime=routeQuery.until || '';eventLevel=routeQuery.severity || 'all';browseQuery=routeQuery.search || '';
 filterRun=routeQuery.run || '';messageSession=routeQuery.session || '';messageChannel=routeQuery.channel || '';hideBroadcasts=routeQuery.broadcasts!=='show';eventComponent=routeQuery.component || '';minimumSeverity=routeQuery.minimum!=='false';
 selectedMessage=undefined;error='';notice='';
 const memory=recalledView<ViewMemory>(currentRoute);viewReady=!!memory;
 messages=memory?.messages || [];events=memory?.events || [];
 nextMessage=memory?.nextMessage;nextEvent=memory?.nextEvent;
 calls=memory?.calls||[];smsMessages=memory?.sms||[];incomingSms=memory?.incoming||[];dispatchCalls=memory?.dispatch||[];nextRecord=memory?.nextRecord;nextIncoming=memory?.nextIncoming;
 if(routeQuery.recipient){smsRecipient=routeQuery.recipient;callRecipient=routeQuery.recipient;}
 if(screen==='subscribers'){const source=phones.find(phone=>String(phone.id)===routeQuery.phone);draft=create(SubscriberSchema,source?{identityKind:[IdentityKind.IMSI,IdentityKind.IMEI].includes(source.identityKind)?source.identityKind:IdentityKind.UNSPECIFIED,identity:[IdentityKind.IMSI,IdentityKind.IMEI].includes(source.identityKind)?source.identity:'',enabled:true}:{});}
 void refresh().then(()=>tick()).then(()=>window.scrollTo(0,memory?.scroll || 0));
}

async function refresh(live = false) {
 const version = ++requestVersion;
 const activeScreen = screen, activeId = recordId;
 loading = true;
 try {
  const browsingDirectory = ['phones','subscribers'].includes(activeScreen) && activeId === undefined;
  if ((!live || ['phones','subscribers'].includes(activeScreen)) && !browsingDirectory) {
   const [directory,observed]=await Promise.all([
    client.listSubscribers({}),
    activeScreen === 'phones' ? undefined : client.listPhones({}),
   ]);
   if(version!==requestVersion)return;
   subscribers=directory.subscribers;
   if(observed)phones=observed.phones;
   directoryLoaded=true;
  }
  if(activeId!==undefined&&['calls','sms','dispatch'].includes(activeScreen)){viewReady=true;return;}
  const directoryQuery={limit:RECORD_LIST_PAGE_SIZE,offset:Number(routeQuery.offset||0),text:routeQuery.search||''};
  if (activeScreen === 'subscribers') {
   const [results,page,source] = await Promise.all([
    activeId===undefined ? undefined : client.listRegistrations({}),
    activeId===undefined&&!action ? client.listSubscribers(directoryQuery) : undefined,
    action==='new' && /^\d+$/.test(routeQuery.phone || '') ? client.getPhone({id:BigInt(routeQuery.phone)}) : undefined,
   ]);
   if(version !== requestVersion) return;
   if(results) registrations = results.registrations;
   if(page){subscriberRows=page.subscribers;directoryNext=page.nextOffset;directoryTotal=page.totalMatches;}
   if(source && !draft.identity && [IdentityKind.IMSI,IdentityKind.IMEI].includes(source.identityKind)) {
    draft=create(SubscriberSchema,{identityKind:source.identityKind,identity:source.identity,enabled:true});
   }
   if (action === 'edit') { const current = subscribers.find(s=>s.id===activeId); if(current && draft.id !== current.id) draft = create(SubscriberSchema,{...current}); }
  } else if (activeScreen === 'phones') {
   if(activeId === undefined) {
    const [active,inactive] = await Promise.all([
     client.listPhones({...directoryQuery,offset:Number(routeQuery.activeOffset||0),phoneActivity:PhoneActivityFilter.ACTIVE}),
     client.listPhones({...directoryQuery,offset:Number(routeQuery.inactiveOffset||0),phoneActivity:PhoneActivityFilter.INACTIVE}),
    ]);
    if(version !== requestVersion) return;
    activePhonePage=active;inactivePhonePage=inactive;
   } else {
    const [phone,results,page] = await Promise.all([
     client.getPhone({id:activeId}).catch(e=>{if(e instanceof ConnectError&&e.code===Code.NotFound)return undefined;throw e;}),
     client.listRegistrations({}),
     client.listMessages({limit:RECORD_LIST_PAGE_SIZE,phoneId:activeId,hideBroadcasts:true,beforeId:cursor()}),
    ]);
    if(version !== requestVersion) return;
    phoneDetail=phone;
    if(linkedPhoneId!==activeId){linkedPhoneId=activeId;linkSubscriber=phone?.subscriberId?.toString()||'';}
    registrations=results.registrations;
    messages=page.messages;nextMessage=page.nextBeforeId;messageTotal=page.totalMatches;
   }
  } else if (activeScreen === 'sms') {
   const outgoingVisible=routeQuery.direction!=='incoming';const incomingVisible=routeQuery.direction!=='outgoing';
   const [outbox,inbox]=await Promise.all([
    outgoingVisible?client.listRecords({...recordQuery('sms',routeQuery),kind:RecordKind.SMS,beforeId:cursor()}):undefined,
    incomingVisible?client.listRecords({...recordQuery('sms',routeQuery),kind:RecordKind.INCOMING_SMS,beforeId:cursor('incomingBefore')}):undefined,
   ]);if(version!==requestVersion)return;
   smsMessages=outbox?.sms||[];nextRecord=outbox?.nextBeforeId;recordTotal=outbox?.totalMatches||0n;
   incomingSms=inbox?.incomingSms||[];nextIncoming=inbox?.nextBeforeId;incomingTotal=inbox?.totalMatches||0n;
  } else if (activeScreen === 'dispatch') {
   const [history,members]=await Promise.all([client.listRecords({...recordQuery('dispatch',routeQuery),beforeId:cursor()}),client.listRegistrations({})]);
   if(version!==requestVersion)return;
   dispatchCalls=history.dispatch;nextRecord=history.nextBeforeId;recordTotal=history.totalMatches;
   registrations=members.registrations;
   if(!dispatchNetwork)dispatchNetwork=registrations.find(r=>r.service===RegistrationService.DISPATCH&&r.state===RegistrationState.REGISTERED)?.network||'';
  } else if (activeScreen === 'calls') {
   const result=await client.listRecords({...recordQuery('calls',routeQuery),beforeId:cursor()});if(version!==requestVersion)return;
   calls=result.calls;nextRecord=result.nextBeforeId;recordTotal=result.totalMatches;
  } else if (activeScreen === 'messages' || activeScreen === 'sessions') {
   if (activeId !== undefined) { const result = await client.getMessage({id:activeId}); if(version !== requestVersion) return; selectedMessage = result; }
   else {
    const page = await client.listMessages({...journalQuery(),beforeId:cursor()});
    if(version !== requestVersion) return; messages = page.messages; nextMessage = page.nextBeforeId; messageTotal = page.totalMatches;
   }
  } else if (activeScreen === 'events') {
   const page = await client.listEvents({...eventsQuery(),beforeId:cursor()}); if(version !== requestVersion) return; events = page.events; nextEvent=page.nextBeforeId; eventTotal=page.totalMatches;
  }
  else if (activeScreen === 'overview') { const page=await client.listMessages({limit:6,hideBroadcasts:true}); if(version !== requestVersion) return; messages=page.messages; }
  viewReady=true;
 } catch(e) { if(version===requestVersion) error=String(e); }
 finally { if(version===requestVersion) loading=false; }
}
async function startDispatch(e: SubmitEvent) {
 e.preventDefault();if(busy)return;busy=true;error='';notice='';
 if(!dispatchRequestId)dispatchRequestId=globalThis.crypto?.randomUUID?.() || `${Date.now()}-${Math.random()}`;
 try {
  const result=await client.startDispatch({network:dispatchNetwork,groupId:dispatchGroup,talkerId:dispatchTalker,durationMs:dispatchSeconds*MILLISECONDS_PER_SECOND,requestId:dispatchRequestId});
  notice=`Dispatch ${result.id} queued for group ${result.groupId}.`;
  dispatchRequestId='';await refresh();
 }catch(e){error=String(e);}finally{busy=false;}
}
async function endDispatch(id: bigint) {
 if(busy)return;busy=true;error='';
 try{await client.endDispatch({id});await refresh();}catch(e){error=String(e);}finally{busy=false;}
}
async function startCall(e: SubmitEvent) {
 e.preventDefault(); if(busy)return; busy=true;error='';notice='';
 if(!callRequestId) callRequestId = globalThis.crypto?.randomUUID?.() || `${Date.now()}-${Math.random()}`;
 try {
  const result = await client.startCall({recipientImsi:callRecipient,callerNumber:callCaller,requestId:callRequestId});
  notice=`Call ${result.id} queued for handset paging.`;
  callRequestId=''; await refresh();
 } catch(e){error=String(e);}finally{busy=false;}
}
async function endCall(id: bigint) {
 if(busy)return;busy=true;error='';
 try { await client.endCall({id}); await refresh(); } catch(e){error=String(e);}finally{busy=false;}
}
async function sendSms(e: SubmitEvent) {
 e.preventDefault(); if(busy)return; busy=true;error='';notice='';
 if(!smsRequestId) smsRequestId = globalThis.crypto?.randomUUID?.() || `${Date.now()}-${Math.random()}`;
 try {
  const result=await client.sendSms({recipientImsi:smsRecipient,sender:smsSender,text:smsText,requestId:smsRequestId});
  notice=`SMS ${result.id} queued. Delivery requires the handset RP acknowledgement.`;
  smsRequestId='';smsText='';await refresh();
 } catch(e){error=String(e);}finally{busy=false;}
}
async function saveSubscriber(e: SubmitEvent) {
 e.preventDefault(); if(busy)return; busy=true; error='';
 try {
  const body={id:draft.id,name:draft.name,identityKind:draft.identityKind,identity:draft.identity,enabled:draft.enabled,notes:draft.notes,phoneNumber:draft.phoneNumber,expectedRevision:draft.revision};
  const saved = draft.id ? await client.updateSubscriber(body) : await client.createSubscriber(body);
  if(!draft.id&&routeQuery.phone){try{await client.linkPhone({phoneId:BigInt(routeQuery.phone),subscriberId:saved.id});}catch(e){await goto(href('subscribers',saved.id));throw new Error(`Subscriber created, but phone association failed: ${String(e)}`);}}
  await goto(href('subscribers',saved.id));
 } catch(e) { error=String(e); revisionConflict=e instanceof ConnectError&&e.code===Code.Aborted&&!!draft.id; } finally {busy=false;}
}
async function reloadSubscriber() {
 busy=true;
 try { const current=(await client.listSubscribers({})).subscribers.find(s=>s.id===draft.id); if(current){draft=create(SubscriberSchema,{...current});error='';revisionConflict=false;} else error='Subscriber was removed.'; }
 catch(e) { error=String(e); } finally {busy=false;}
}
async function removeSubscriber() {
 if(!selectedSubscriber||busy)return;busy=true;error='';
 try {await client.deleteSubscriber({id:selectedSubscriber.id,expectedRevision:selectedSubscriber.revision});await goto(href('subscribers'));}catch(e){error=String(e);}finally{busy=false;}
}
async function associate() {
 if(!selectedPhone||busy)return;busy=true;error='';
 try{await client.linkPhone({phoneId:selectedPhone.id,subscriberId:linkSubscriber?BigInt(linkSubscriber):undefined});await refresh();notice='Phone association saved. Existing raw messages are unchanged.';}catch(e){error=String(e);}finally{busy=false;}
}
async function controlCell() {
 if(busy)return;busy=true;error='';
 try{const result=await client.control({action:snapshot.lifecycle===Lifecycle.RUNNING?ControlAction.STOP:ControlAction.START});notice=result.message;}catch(e){error=String(e);}finally{busy=false;}
}

beforeNavigate(saveView);
afterNavigate(({ to }) => {
 if (to?.route.id) parseRoute(to.url, to.route.id, to.params ?? {});
});

onMount(()=>{
 window.addEventListener('pagehide',saveView);
 const console = connectConsole();
 const { link } = console;
 const liveScreens = new Set(['overview','messages','sessions','events','phones','subscribers','sms','calls','dispatch']);
 let refreshTimer: number | undefined;
 let revision: string | undefined;
 let refreshPending = false;

 function scheduleRefresh() {
   if (!refreshPending || refreshTimer !== undefined || !liveScreens.has(screen)) return;
   refreshTimer = window.setTimeout(async () => {
     if (loading) {
       refreshTimer = undefined;
       scheduleRefresh();
       return;
     }
     refreshPending = false;
     try {
       if (link.connected && liveScreens.has(screen)) await refresh(true);
     } finally {
       refreshTimer = undefined;
       scheduleRefresh();
     }
   }, RECORD_REFRESH_INTERVAL_MS);
 }

 const unsubscribe = onConsoleUpdate(event => {
   if (event.case !== 'snapshot') return;
   snapshot = event.value;
   const current = `${snapshot.runId}:${snapshot.lifecycle}:${snapshot.recordsRevision}`;
   if (current !== revision) {
     refreshPending = true;
     revision = current;
   }
   scheduleRefresh();
 });
 const activityTimer = window.setInterval(() => {
   if (screen === 'phones' && recordId === undefined && link.connected) {
     refreshPending = true;
     scheduleRefresh();
   }
 }, PHONE_ACTIVITY_REFRESH_MS);
 let wasConnected = false;
 const stopLiveStatus = $effect.root(() => {
   $effect(() => {
     connected = link.connected;
     if (link.connected) wasConnected = true;
     connectionError = link.error?.message ?? (!link.connected && (wasConnected || link.status === 'closed') ? 'Live connection unavailable' : '');
   });
 });
 return () => {
   unsubscribe();
   refreshPending = false;
   window.clearTimeout(refreshTimer);
   window.clearInterval(activityTimer);
   stopLiveStatus();
   console.close();
   window.removeEventListener('pagehide',saveView);
 };

});
</script>

<svelte:head><title>DIMRS / {title}</title></svelte:head>
<div class="shell">
<header class="mast"><a class="markwrap" href={href('overview')} aria-label="DIMRS overview"><div class="mark"><b>DIMRS</b></div><div class="sub">Base station console</div></a><div class="mast-graphic" aria-hidden="true"></div><div class="who"><strong>Cell {numeric(snapshot.cell,'Cell') ?? '—'}</strong><span>Carrier {numeric(snapshot.cell,'Carrier') ?? '—'} / color {numeric(snapshot.cell,'Color code') ?? '—'}</span></div></header>
<nav class="nav" aria-label="Console sections">{#each sections as [id,label]}<a class:on={screen===id} aria-current={screen===id?'page':undefined} href={href(id)}>{label}</a>{/each}</nav>
<HealthStrip {snapshot} {connected}/>
{#if !connected}<div class="connection-banner">{connectionError?'Connection lost. Displayed values may be stale.':'Connecting to the cell…'} {connectionError}</div>{/if}
{#if error}<div class="alert bad" role="alert">{error}</div>{/if}
{#if notice}<div class="alert" role="status">{notice}</div>{/if}
{#if screen==='overview'}
<section class="hero"><div class="heroL"><div class="arcs" aria-hidden="true"></div><span class="eyebrow">Cell {numeric(snapshot.cell,'Cell') ?? '—'} / live operations</span><h1>{snapshot.lifecycle===Lifecycle.RUNNING?'ON AIR':Lifecycle[snapshot.lifecycle] || 'OFFLINE'}</h1><div class="pills"><span class:live={connected}>{connected?'Connected':'Disconnected'}</span><span>{snapshot.slotsElapsed.toLocaleString()} slots</span><span>Slot {snapshot.slotNumber}</span></div></div><div class="heroR"><div class="freq"><b>{frequency('Downlink')}</b><span>MHz downlink</span></div><div class="freq"><b>{frequency('Uplink')}</b><span>MHz uplink</span></div></div></section>
<div class="overview-toolbar"><button class="primary" disabled={!connected||busy||[Lifecycle.STARTING,Lifecycle.STOPPING].includes(snapshot.lifecycle)} onclick={controlCell}>{snapshot.lifecycle===Lifecycle.RUNNING?'Stop cell':'Start cell'}</button><span>Starts or stops the whole cell.</span></div>
<div class="overview-activity"><ActiveOperations run={snapshot.runId} revision={snapshot.recordsRevision} {connected} {phones} {subscribers}/></div><div class="overview-band"><section class="wide"><h2>Latest L3 messages</h2><p class="muted">Received and transmitted PDUs.</p><MessageTable {messages} {phones} {subscribers}/><a class="more" href={href('messages')}>Open global journal →</a></section><section><h2>Channel pool</h2><div class="pool-count">{snapshot.assignments.length}<em>/{numeric(snapshot.cell,'Pool capacity') ?? '—'}</em></div><p class="muted">Assigned dedicated channels</p><div class="pool-grid">{#each [1,2,3,4,5,7,8,9,10,11] as offset}<a class:used={snapshot.assignments.some(a=>a.offset===offset)} href={href('channels')}>{offset.toString().padStart(2,'0')}</a>{/each}</div><h2 class="spaced">Runtime</h2><Metrics rows={snapshot.counters.slice(0,5)}/></section></div>
{:else}
<div class="crumbs"><a href={href('overview')}>Overview</a><span>/</span><a href={href(screen)}>{titles[screen]}</a>{#if recordId}<span>/ #{recordId.toString()}</span>{/if}</div>
<header class="section-heading"><div><span class="eyebrow">CELL {numeric(snapshot.cell,'Cell') ?? '—'} / {titles[screen]}</span><h1>{title}</h1></div><div class="section-frequency"><b>{frequency('Downlink')}</b><span>MHz downlink</span></div></header>
<main>


{#if recordId!==undefined&&['calls','sms','dispatch'].includes(screen)}<RecordDetailPage kind={recordKind(screen,routeQuery)} id={recordId} {subscribers} {connected}/>{:else if screen==='talkgroups'&&recordId!==undefined}<TalkgroupPage group={Number(recordId)} network={routeQuery.network||''} query={routeQuery} {connected} running={snapshot.lifecycle===Lifecycle.RUNNING} {phones} {subscribers}/>{:else if screen==='hub-talkgroups'}
<HubTalkgroups/>
{:else if screen==='channels'}
<h2>Logical channels</h2><div class="table-scroll"><table><thead><tr><th>Channel</th><th>Purpose</th><th>Direction</th></tr></thead><tbody>{#each [['PCCH','Primary control channel for broadcast and common control','Downlink'],['BCCH','Cell and system information','Downlink'],['CCCH','Paging, access responses and shared signaling','Downlink'],['RACH','Random access and channel requests','Uplink'],['DCCH','Assigned control signaling','Uplink / downlink'],['TCCH','Traffic-channel system information','Downlink'],['ACCH','Signaling alongside voice traffic','Uplink / downlink'],['TCH','Call and talkgroup speech','Uplink / downlink']] as [channel,purpose,direction]}<tr><td><a href={href('messages',undefined,{channel,run:snapshot.runId,broadcasts:'show'})}>{channel}</a></td><td>{purpose}</td><td>{direction}</td></tr>{/each}</tbody></table></div><h2>Active assignments</h2><div class="table-scroll"><table><thead><tr><th>Channel</th><th>Offset / interleave</th><th>Reference</th><th>Reason</th><th>Session</th></tr></thead><tbody>{#each snapshot.assignments as a (a.sessionId)}<tr><td><a href={href('messages',undefined,{session:a.sessionId,run:snapshot.runId})}>${a.channelIdentifier.toString(16).toUpperCase()}</a></td><td>{a.offset} / {a.interleave}</td><td class="mono">${a.randomReference.toString(16).toUpperCase()}</td><td>{a.setupReason}</td><td class="mono"><a href={href('sessions',undefined,{session:a.sessionId,run:snapshot.runId})}>{a.sessionId}</a></td></tr>{:else}<tr><td colspan="5" class="empty">No dedicated channels assigned.</td></tr>{/each}</tbody></table></div>
{:else if screen==='subscribers'}
{#if action==='new'||action==='edit'}
{#if action==='edit' && !selectedSubscriber}<p>{directoryLoaded?'Subscriber not found.':'Loading…'}</p>{:else}<form class="admin-form" onsubmit={saveSubscriber}><label>Name<input required maxlength={MAX_SUBSCRIBER_NAME_CHARACTERS} bind:value={draft.name}/></label><label>Expected identity type<select bind:value={draft.identityKind} required><option value={IdentityKind.UNSPECIFIED}>Select identity type</option><option value={IdentityKind.IMSI}>IMSI</option><option value={IdentityKind.IMEI}>IMEI</option>{#if action==='edit'&&![IdentityKind.IMSI,IdentityKind.IMEI,IdentityKind.UNSPECIFIED].includes(draft.identityKind)}<option value={draft.identityKind}>{identityLabel(draft.identityKind)}</option>{/if}</select></label><label>Identity<input required maxlength={MAX_IDENTITY_CHARACTERS} bind:value={draft.identity} inputmode="numeric" pattern={[IdentityKind.IMSI,IdentityKind.IMEI].includes(draft.identityKind)?"[0-9]{1,15}":undefined} placeholder="316010000000001"/><small>Digits only. An IMEI is 15 digits.</small></label><label>Phone number<input type="tel" maxlength={MAX_SUBSCRIBER_NUMBER_CHARACTERS} pattern="[+]?[0-9]+" bind:value={draft.phoneNumber} placeholder="1001"/><small>Optional.</small></label><label class="check"><input type="checkbox" bind:checked={draft.enabled}/>Allow registration</label><label>Notes<textarea rows="3" maxlength={MAX_NOTES_CHARACTERS} bind:value={draft.notes}></textarea></label><div class="toolbar"><button class="primary" disabled={busy||!connected||draft.identityKind===IdentityKind.UNSPECIFIED}>Save subscriber</button>{#if revisionConflict}<button type="button" disabled={busy||!connected} onclick={reloadSubscriber}>Reload subscriber</button>{/if}<a href={href('subscribers')}>Cancel</a></div></form>{/if}
{:else if recordId && selectedSubscriber}
{#if action==='remove'}<h2>Confirm removal</h2><p>Remove {selectedSubscriber.name}? Message history and observed phone associations will remain.</p><div class="toolbar"><button class="danger" disabled={busy||!connected} onclick={removeSubscriber}>Remove subscriber</button><a href={href('subscribers',recordId)}>Keep record</a></div>{:else}<dl class="details"><dt>Record ID</dt><dd><CopyValue value={selectedSubscriber.id.toString()} name="subscriber ID"/></dd><dt>Name</dt><dd>{selectedSubscriber.name}</dd><dt>Expected identity</dt><dd>{identityLabel(selectedSubscriber.identityKind)} {selectedSubscriber.identity}</dd><dt>Phone number</dt><dd>{selectedSubscriber.phoneNumber || 'Unassigned'}</dd><dt>State</dt><dd>{selectedSubscriber.enabled?'Enabled':'Disabled'}</dd><dt>Notes</dt><dd>{selectedSubscriber.notes || '—'}</dd><dt>Registration results</dt><dd>{#each registrations.filter(r=>r.subscriberId===selectedSubscriber?.id) as r}<p>{registrationState(r)} · {date(r.unixMs)} · {r.detail}</p>{:else}No registration results.{/each}</dd></dl><div class="toolbar">{#each phones.filter(phone=>phone.subscriberId===selectedSubscriber.id) as phone}<a href={href('phones',phone.id)}>{phoneLabel(phone,subscribers)}</a>{/each}{#if selectedSubscriber.imsi}<a href={href('calls',undefined,{imsi:selectedSubscriber.imsi})}>Calls</a><a href={href('sms',undefined,{imsi:selectedSubscriber.imsi})}>SMS</a>{/if}<a href={href('subscribers',recordId)+'/edit'}>Edit subscriber</a><a href={href('subscribers',recordId)+'/remove'}>Remove subscriber</a></div>{/if}
{:else if recordId}<p>{directoryLoaded?'Subscriber not found or removed.':'Loading…'}</p>
{:else}<form class="filters" onsubmit={(e)=>{e.preventDefault();applyBrowse();}}><label>Find subscriber<input type="search" bind:value={browseQuery} placeholder="Name, number or identity"/></label><button>Apply search</button><a href={href('subscribers')}>Clear</a></form><div class="toolbar"><a class="button primary" href={href('subscribers','new')}>Add subscriber</a><span>{directoryTotal.toString()} records</span></div><div class="table-scroll"><table><thead><tr><th>Name</th><th>Phone number</th><th>Expected identity</th><th>State</th><th>Actions</th></tr></thead><tbody>{#each subscriberRows as s (s.id)}<tr><td><a href={href('subscribers',s.id)}>{s.name}</a></td><td class="mono">{s.phoneNumber || '—'}</td><td class="mono">{identityLabel(s.identityKind)} {s.identity}</td><td>{s.enabled?'Enabled':'Disabled'}</td><td><a href={href('subscribers',s.id)+'/edit'}>Edit</a> · <a href={href('subscribers',s.id)+'/remove'}>Remove</a></td></tr>{:else}<tr><td colspan="5" class="empty">{routeQuery.search?'No subscribers match this search.':'No subscribers provisioned.'}</td></tr>{/each}</tbody></table></div><Pager {screen} query={routeQuery} param="offset" pageSize={RECORD_LIST_PAGE_SIZE} next={directoryNext} total={directoryTotal} count={subscriberRows.length}/>{/if}
{:else if screen==='phones'}

{#if selectedPhone}{#if /^\d{15}$/.test(selectedPhone.imsi)}<div class="toolbar"><a href={href('sms',undefined,{recipient:selectedPhone.imsi})}>Send SMS to this phone</a><a href={href('calls',undefined,{recipient:selectedPhone.imsi})}>Call this phone</a></div>{:else}<p class="note">No IMSI is known for this phone yet.</p>{/if}<dl class="details"><dt>Identity</dt><dd>{identityLabel(selectedPhone.identityKind)} <CopyValue value={selectedPhone.identity} name="phone identity"/></dd><dt>IMEI</dt><dd class="mono">{selectedPhone.imeis.join(', ') || 'Not reported'}</dd><dt>Session</dt><dd><a href={href('sessions',undefined,{session:selectedPhone.sessionId,run:selectedPhone.runId})}>{selectedPhone.sessionId}</a><Info label="Session" text={sessionHelp}/></dd><dt>Identified by</dt><dd>{identitySource(selectedPhone.associationEvidence)}</dd><dt>Subscriber</dt><dd>{#if selectedPhone.subscriberId!==undefined}<a href={href('subscribers',selectedPhone.subscriberId)}>{selectedPhone.subscriberName || `Subscriber ${selectedPhone.subscriberId}`}</a>{:else}<a href={href('subscribers','new',{phone:String(selectedPhone.id)})}>Create subscriber</a>{/if} {selectedPhone.subscriberDeleted?'(removed record)':''}</dd><dt>First / last seen</dt><dd>{date(selectedPhone.firstUnixMs)} / {date(selectedPhone.lastUnixMs)}</dd></dl><form class="toolbar" onsubmit={(e)=>{e.preventDefault();void associate();}}><label>Find subscriber<input type="search" bind:value={browseQuery} placeholder="Name, number or identity"/></label><label>Subscriber association<select bind:value={linkSubscriber}><option value="">Unassociated</option>{#each subscribers.filter(s=>`${s.name} ${s.phoneNumber} ${s.identity}`.toLowerCase().includes(browseQuery.toLowerCase())) as s}<option value={String(s.id)}>{s.name} · {s.phoneNumber || s.identity}</option>{/each}</select></label><button disabled={busy||!connected}>Save association</button></form><h2>Registration results</h2>{#each phoneRegistrations(selectedPhone) as r}<dl class="details"><dt>Service / result</dt><dd>{registrationState(r)}</dd><dt>Time / network</dt><dd>{date(r.unixMs)} · {r.network}</dd><dt>Assigned identity</dt><dd class="mono">IMSI {r.imsi} · TMSI {r.tmsi.toString(16).toUpperCase()} · Individual {r.individualId.toString(16).toUpperCase()}</dd><dt>Details</dt><dd>{r.detail} · {r.authenticated?'Authenticated':'No cryptographic authentication'}</dd></dl>{:else}<p>No registration result for this session.</p>{/each}<h2>Related activity</h2><div class="toolbar"><a href={href('calls',undefined,{phone:String(selectedPhone.id)})}>Calls</a><a href={href('sms',undefined,{phone:String(selectedPhone.id)})}>SMS</a><a href={href('dispatch',undefined,{phone:String(selectedPhone.id)})}>PTT</a><a href={href('messages',undefined,{phone:String(selectedPhone.id)})}>Filter global L3 journal</a></div><PhoneActivity phone={selectedPhone} {phones} {subscribers} {connected}/><h2>L3</h2><p class="muted">Messages associated with this phone. Routine system-information broadcasts are hidden.</p><MessageTable {messages} {phones} {subscribers}/><Pager {screen} id={selectedPhone.id} query={routeQuery} next={nextMessage} total={messageTotal} count={messages.length}/>
{:else if recordId}<p>{directoryLoaded?'Phone not found.':'Loading…'}</p>{:else}<form class="filters" onsubmit={(e)=>{e.preventDefault();applyBrowse();}}><label>Find phone<input type="search" bind:value={browseQuery} placeholder="Name, number, IMSI or IMEI"/></label><button>Apply search</button><a href={href('phones')}>Clear</a></form>
<p class="muted">Active phones were heard by the running cell in the last 15 minutes.</p>
{#each [
 { heading: 'Active phones', page: activePhonePage, param: 'activeOffset', empty: 'No active phones' },
 { heading: 'Offline or inactive', page: inactivePhonePage, param: 'inactiveOffset', empty: 'No offline or inactive phones' },
] as group (group.heading)}
<section>
 <h2>{group.heading}</h2>
 <div class="table-scroll"><table><thead><tr><th>Phone / identity</th><th>Subscriber</th><th>Last seen</th><th>Messages</th></tr></thead><tbody>{#each group.page?.phones ?? [] as p (p.id)}<tr><td><a href={href('phones',p.id)}>{phoneLabel(p,[])}</a><small class="mono">{p.identity}</small></td><td>{#if p.subscriberId!==undefined}<a href={href('subscribers',p.subscriberId)}>{p.subscriberName || `Subscriber ${p.subscriberId}`}</a>{:else}<a href={href('subscribers','new',{phone:String(p.id)})}>Create subscriber</a>{/if}{p.subscriberDeleted?' (removed)':''}</td><td>{date(p.lastUnixMs)}</td><td>{p.messages.toString()}</td></tr>{:else}<tr><td colspan="4" class="empty">{group.page ? group.empty : 'Loading phones…'}</td></tr>{/each}</tbody></table></div>
 {#if group.page}<Pager {screen} query={routeQuery} param={group.param} pageSize={RECORD_LIST_PAGE_SIZE} next={group.page.nextOffset} total={group.page.totalMatches} count={group.page.phones.length}/>{/if}
</section>
{/each}
{/if}
{:else if screen==='sessions'}
<dl class="details"><dt>Session</dt><dd><CopyValue value={messageSession} name="session ID"/><Info label="Session" text={sessionHelp}/></dd><dt>Run</dt><dd><CopyValue value={filterRun} name="run ID"/></dd></dl><div class="toolbar"><a href={href('messages',undefined,{session:messageSession,run:filterRun})}>Filter global L3 journal to this session</a>{#each phones.filter(p=>p.sessionId===messageSession&&(!filterRun||p.runId===filterRun)) as phone}<a href={href('phones',phone.id)}>{phoneLabel(phone,subscribers)}</a>{/each}</div><h2>Session messages</h2><MessageTable {messages} {phones} {subscribers}/><Pager {screen} query={routeQuery} next={nextMessage} total={messageTotal} count={messages.length}/>
{:else if screen==='messages'}
{#if recordId && selectedMessage}
<dl class="details"><dt>Message ID / time</dt><dd><CopyValue value={selectedMessage.id.toString()} name="message ID"/> · {date(selectedMessage.unixMs)}</dd><dt>Run</dt><dd><a href={href('messages',undefined,{run:selectedMessage.runId})}>{selectedMessage.runId}</a></dd>{#if selectedMessage.integrity===Integrity.CRC_VALID||selectedMessage.integrity===Integrity.CRC_FAILED}<dt>CRC</dt><dd>{selectedMessage.integrity===Integrity.CRC_VALID?'Passed':'Failed'}</dd>{/if}<dt>Session</dt><dd>{#if selectedMessage.sessionId}<a href={href('sessions',undefined,{session:selectedMessage.sessionId,run:selectedMessage.runId})}>{selectedMessage.sessionId}</a>{:else}Unassociated{/if}<Info label="Session" text={sessionHelp}/></dd>{#if selectedMessage.sentIdentityKind}<dt>Sent identity</dt><dd class="mono">{identityLabel(selectedMessage.sentIdentityKind)} {selectedMessage.sentIdentity}</dd>{/if}<dt>Phone</dt><dd>{#if selectedMessage.phoneId !== undefined}{@const phone=phones.find(p=>p.id===selectedMessage?.phoneId)}<a href={href('phones',selectedMessage.phoneId)}>{phone?phoneLabel(phone,subscribers):`Phone ${selectedMessage.phoneId}`}</a>{:else}Unassociated{/if}</dd><dt>Source</dt><dd>{label(Direction[selectedMessage.direction])} {selectedMessage.channel} · slot {selectedMessage.slotNumber}{#if selectedMessage.sampleIndex!==undefined}{' · sample '}{selectedMessage.sampleIndex.toString()}{/if}</dd></dl>
{#if selectedMessage.parseError}<div class="alert bad">{selectedMessage.parseError}</div>{/if}
<h2>Decoded fields</h2>{#if selectedMessage.decoded}<FieldTable value={selectedMessage.decoded}/><details><summary>Decoded JSON</summary><pre>{JSON.stringify(selectedMessage.decoded,null,2)}</pre></details>{:else}<p>No structured decoder result.</p>{/if}
{#if selectedMessage.undecoded.length}<h2>Undecoded content</h2><ul>{#each selectedMessage.undecoded as range}<li>{range}</li>{/each}</ul>{/if}
<details><summary>Raw L3 PDU · {selectedMessage.rawPdu.length} octets</summary><pre>{rawLines(selectedMessage.rawPdu)}</pre></details><details><summary>Show bits</summary><pre>{bits(selectedMessage.rawPdu)}</pre></details>
{:else if recordId}<p>Loading message…</p>{:else}
<form class="filters" onsubmit={(e)=>{e.preventDefault();applyFilters();}}><label>Search<input type="search" bind:value={messageText} placeholder="Message name"/></label><label>Direction<select bind:value={messageDirection}><option value="all">All</option><option value={String(Direction.UPLINK)}>Uplink</option><option value={String(Direction.DOWNLINK)}>Downlink</option></select></label><label>Phone<select bind:value={messagePhone}><option value="all">All</option><option value="unassociated">Unassociated only</option>{#each phones as p}<option value={String(p.id)}>{phoneLabel(p,subscribers)}</option>{/each}</select></label><label>Protocol<select aria-label="Protocol" bind:value={protocol}><option value="">All protocols</option>{#each [['0','Null'],['3','Call control'],['5','Mobility management'],['6','Radio resource'],['7','Radio resource 2'],['9','SMS'],['11','Supplementary services'],['13','Dispatch control'],['14','Dispatch control 2']] as [value,name]}<option {value}>{name}</option>{/each}</select></label><details class="advanced-filters" open={Boolean(filterRun||messageSession||messageChannel)}><summary>Channel, run and session</summary><label>Channel<select aria-label="Channel" bind:value={messageChannel}><option value="">All channels</option>{#each ['BCCH','PCCH','CCCH','DCCH','ACCH','TCCH'] as channel}<option value={channel}>{channel}</option>{/each}</select></label><label>Session<input bind:value={messageSession}/></label><label>Run<input bind:value={filterRun} placeholder="All runs"/></label></details><label class="check"><input type="checkbox" bind:checked={hideBroadcasts}/>Hide routine broadcasts</label><label>From<input type="datetime-local" bind:value={fromTime}/></label><label>Until<input type="datetime-local" bind:value={toTime}/></label><button class="primary" disabled={!connected}>Apply filters</button><a href={href('messages')}>Clear filters</a></form><MessageTable {messages} {phones} {subscribers}/><Pager {screen} query={routeQuery} next={nextMessage} total={messageTotal} count={messages.length}/>{/if}
{:else if screen==='events'}
<div class="toolbar"><a href={href('messages')}>Global L3 messages →</a><a href={href('phones')}>Per-phone histories →</a></div><form class="filters" onsubmit={(e)=>{e.preventDefault();applyFilters();}}><label>Search<input type="search" bind:value={eventText}/></label><label>Phone<select aria-label="Event phone" bind:value={messagePhone}><option value="all">All phones</option>{#each phones as phone}<option value={String(phone.id)}>{phoneLabel(phone,subscribers)}</option>{/each}</select></label><label>Component<input bind:value={eventComponent} placeholder="All components"/></label><label>Run<input bind:value={filterRun} placeholder="All runs"/></label><label>From<input type="datetime-local" bind:value={fromTime}/></label><label>Until<input type="datetime-local" bind:value={toTime}/></label><label>Severity<select bind:value={eventLevel}><option value="all">All</option>{#each [EventLevel.INFO,EventLevel.WARNING,EventLevel.ERROR] as level}<option value={String(level)}>{EventLevel[level]}</option>{/each}</select></label><label class="check"><input type="checkbox" bind:checked={minimumSeverity}/>Severity and higher</label><button disabled={!connected}>Apply filters</button><a href={href('events')}>Clear filters</a></form><div class="toolbar"><button onclick={()=>presetEvents('',String(EventLevel.WARNING))}>Warnings and errors</button><button onclick={()=>presetEvents('','all','dimrs_bts::runtime')}>Radio events</button><button onclick={()=>presetEvents('registration',String(EventLevel.WARNING))}>Registration failures</button></div><div class="table-scroll"><table><thead><tr><th>Time</th><th>Level</th><th>Component</th><th>Event</th></tr></thead><tbody>{#each events as e (e.id)}<tr><td>{date(e.unixMs)}</td><td>{EventLevel[e.level]}</td><td><a href={href('events',undefined,{component:e.component,run:e.runId})}>{e.component}</a></td><td>{e.message}</td></tr>{:else}<tr><td colspan="4" class="empty">No events match this view.</td></tr>{/each}</tbody></table></div><Pager {screen} query={routeQuery} next={nextEvent} total={eventTotal} count={events.length}/>
{:else if screen==='sms'}
<section class="panel"><h2>Send a text message</h2><p>Messages are stored until a registered handset answers paging.</p>
<form class="admin-form" onsubmit={sendSms}>
<RecipientPicker bind:value={smsRecipient} {subscribers} {phones}/>
<label>Sender number <input aria-label="Sender number" required bind:value={smsSender} oninput={()=>smsRequestId=''} /></label>
<label>Message <textarea aria-label="SMS text" required maxlength={MAX_SMS_TEXT_CHARACTERS} bind:value={smsText} oninput={()=>smsRequestId=''}></textarea></label>
<button disabled={busy||!connected}>Queue SMS</button>
</form></section>
<RecordFilters {screen} query={routeQuery} {phones} {subscribers}/>{#if routeQuery.direction!=='incoming'}<div class="table-scroll"><table><thead><tr><th>ID / recipient</th><th>Text</th><th>Delivery</th><th>Attempts</th><th>Updated</th></tr></thead><tbody>
{#each smsMessages as sms}<tr><td><a href={recordHref(RecordKind.SMS,sms.id)}>{sms.id.toString()}</a><br/><IdentityLink value={sms.recipientImsi} {phones} {subscribers}/></td><td>{sms.text}<br/><span class="muted">From {sms.sender}</span></td><td>{label(SmsState[sms.state])}<br/>{sms.detail}</td><td>{sms.attempts}</td><td>{date(sms.updatedUnixMs)}</td></tr>{:else}<tr><td colspan="5">No outgoing SMS matches this view.</td></tr>{/each}
</tbody></table></div>
<Pager {screen} query={routeQuery} next={nextRecord} total={recordTotal} count={smsMessages.length}/>{/if}{#if routeQuery.direction!=='outgoing'}<h2>From handsets</h2><p class="muted">Local destinations use the numbers configured for subscriber calls.</p>
<div class="table-scroll"><table><thead><tr><th>Sender IMSI</th><th>Destination / text</th><th>Result</th><th>Received</th></tr></thead><tbody>
{#each incomingSms as sms}<tr><td><a href={recordHref(RecordKind.INCOMING_SMS,sms.id)}>SMS {sms.id.toString()}</a><br/><IdentityLink value={sms.senderImsi} {phones} {subscribers}/></td><td>{sms.destination}<br/>{sms.text}</td><td>{sms.detail}{#if sms.rpCause !== undefined}<br/>RP-ERROR {sms.rpCause}{/if}{#if sms.forwardedSmsId !== undefined}<br/><a href={recordHref(RecordKind.SMS,sms.forwardedSmsId)}>Outgoing SMS #{sms.forwardedSmsId.toString()}</a>{/if}</td><td>{date(sms.createdUnixMs)}</td></tr>{:else}<tr><td colspan="4">No handset submissions match this view.</td></tr>{/each}
</tbody></table></div>
<Pager {screen} query={routeQuery} param="incomingBefore" next={nextIncoming} total={incomingTotal} count={incomingSms.length}/>{/if}{:else if screen==='calls'}
<section class="panel"><h2>Incoming call</h2>
<form class="admin-form" onsubmit={startCall}>
<RecipientPicker bind:value={callRecipient} {subscribers} {phones} name="Call recipient IMSI"/>
<label>Caller number <input aria-label="Caller number" required pattern={'[+]?[0-9]{1,20}'} maxlength={MAX_CALLER_NUMBER_CHARACTERS} bind:value={callCaller} oninput={()=>callRequestId=''} /></label>
<button disabled={busy||!connected}>Start incoming call</button>
</form></section>
<RecordFilters {screen} query={routeQuery} {phones} {subscribers}/><div class="table-scroll"><table><thead><tr><th>ID / phone</th><th>Direction / number</th><th>Status</th><th>Updated</th><th>Action</th></tr></thead><tbody>
{#each calls as call (call.id)}<tr><td><a href={recordHref(RecordKind.CALL,call.id)}>{call.id.toString()}</a><br/><IdentityLink value={call.recipientImsi} {phones} {subscribers}/></td><td>{call.mobileOriginated ? "Outgoing" : "Incoming"}<br/>{call.mobileOriginated ? call.calledNumber : call.callerNumber}</td><td>{label(CallState[call.state])}<br/>{call.detail}</td><td>{date(call.updatedUnixMs)}</td><td>{#if ![CallState.ENDED,CallState.FAILED].includes(call.state)}<button disabled={busy||!connected||call.cancellationRequested} onclick={()=>endCall(call.id)}>End call {call.id.toString()}</button>{/if}</td></tr>{:else}<tr><td colspan="5">{filtered?'No calls match this view.':'No call history.'}</td></tr>{/each}
</tbody></table></div>
<Pager {screen} query={routeQuery} next={nextRecord} total={recordTotal} count={calls.length}/>{:else if screen==='dispatch'}
<section class="panel"><h2>Talkgroup controls</h2><p>Select a network and talkgroup to listen through your speakers or transmit audio to registered members.</p>
<form class="admin-form" onsubmit={startDispatch}>
<p><a href={href('hub-talkgroups')}>Manage shared hub talkgroups →</a></p>
<label>Network <select required disabled={microphoneActive} bind:value={dispatchNetwork} onchange={()=>dispatchRequestId=''}><option value="" disabled>Select network</option>{#each dispatchNetworks as network}<option value={network}>{network}</option>{/each}</select></label>
<label>Talkgroup ID <select required disabled={microphoneActive} bind:value={dispatchGroup} onchange={()=>dispatchRequestId=''}>{#each dispatchGroups as group}<option value={group}>{group}</option>{/each}</select></label>
<label>Network talker ID <input type="number" required disabled={microphoneActive} min="1" max={MAX_INDIVIDUAL_ID} step="1" bind:value={dispatchTalker} oninput={()=>dispatchRequestId=''} /></label>
<label>Duration (seconds) <input type="number" required disabled={microphoneActive} min="1" step="1" bind:value={dispatchSeconds} oninput={()=>dispatchRequestId=''} /></label>
<button disabled={microphoneActive||busy||!connected||!dispatchGroups.includes(dispatchGroup)}>Start group signaling</button>
</form>
<TalkgroupListener network={dispatchNetwork} groupId={dispatchGroup} muted={microphoneActive} available={connected && snapshot.lifecycle===Lifecycle.RUNNING && dispatchGroups.includes(dispatchGroup)}/><TalkgroupMicrophone network={dispatchNetwork} groupId={dispatchGroup} talkerId={dispatchTalker} idle={!busy} available={connected && snapshot.lifecycle===Lifecycle.RUNNING && dispatchGroups.includes(dispatchGroup) && Number.isInteger(dispatchTalker) && dispatchTalker>0 && dispatchTalker<=MAX_INDIVIDUAL_ID} onupdate={()=>void refresh()} onactivechange={value=>microphoneActive=value}/><p class="muted">IDs are decimal. The talker ID identifies the network source and should differ from the listening handset.</p></section>
<RecordFilters {screen} query={routeQuery} {phones} {subscribers}/><div class="table-scroll"><table><thead><tr><th>ID / network</th><th>Group / talker</th><th>Status</th><th>Member / channel</th><th>Updated</th><th>Action</th></tr></thead><tbody>
{#each dispatchCalls as call (call.id)}<tr><td><a href={recordHref(RecordKind.DISPATCH,call.id)}>{call.id.toString()}</a><br/>{call.network}</td><td><a href={href('talkgroups',call.groupId,{network:call.network})}>Group {call.groupId}</a><br/>Talker {call.currentTalkerId ?? call.talkerId}</td><td>{label(DispatchState[call.state])}<br/>{call.detail}</td><td>{call.respondingIndividualId ?? '—'} / {call.channelIdentifier === undefined ? '—' : `0x${call.channelIdentifier.toString(16).toUpperCase()}`}</td><td>{date(call.updatedUnixMs)}</td><td>{#if ![DispatchState.ENDED,DispatchState.FAILED].includes(call.state)}<button disabled={busy||!connected||call.cancellationRequested} onclick={()=>endDispatch(call.id)}>End dispatch {call.id.toString()}</button>{/if}</td></tr>{:else}<tr><td colspan="6">{filtered?'No dispatch calls match this view.':'No dispatch call history.'}</td></tr>{/each}
</tbody></table></div>
<Pager {screen} query={routeQuery} next={nextRecord} total={recordTotal} count={dispatchCalls.length}/>
{/if}
</main>
{/if}
<div class="statusbar"><span><i class:online={connected}></i>{connected?'Connected':'Disconnected'} · {Lifecycle[snapshot.lifecycle] || 'Unknown'}</span><span>Dropped events {snapshot.droppedEvents.toString()}</span><span class="mono">{snapshot.runId || 'Awaiting runtime'}</span></div>
<footer><div><a href={href('overview')}>Overview</a><a href={href('events')}>Events</a><a href={href('messages')}>L3 journal</a></div><small>DIMRS · Network operations</small></footer>
</div>
