<script lang="ts">
import { goto } from '$app/navigation';
import {CallState,DispatchState,SmsState,type Phone,type Subscriber} from './gen/operations_pb';
import {href,type Query} from './navigation';
import {phoneLabel,label} from './format';
let {screen,query,phones,subscribers}:{screen:string;query:Query;phones:Phone[];subscribers:Subscriber[]}=$props();
let search=$state(''),phone=$state(''),status=$state(''),direction=$state(''),from=$state(''),until=$state(''),run=$state(''),session=$state(''),group=$state(''),network=$state('');
$effect(()=>{search=query.search||'';phone=query.phone||'';status=query.state||'';direction=query.direction||'';from=query.from||'';until=query.until||'';run=query.run||'';session=query.session||'';group=query.group||'';network=query.network||'';});
let states=$derived(screen==='calls'?Object.entries(CallState).filter(([key,value])=>isNaN(Number(key))&&typeof value==='number'&&value>0):screen==='dispatch'?Object.entries(DispatchState).filter(([key,value])=>isNaN(Number(key))&&typeof value==='number'&&value>0):Object.entries(SmsState).filter(([key,value])=>isNaN(Number(key))&&typeof value==='number'&&value>0));
function apply(e:SubmitEvent){e.preventDefault();void goto(href(screen,undefined,{...query,search,phone,state:status,direction,from,until,run,session,group,network,before:'',incomingBefore:''}));}
</script>
<form class="filters" onsubmit={apply}><label>Search<input type="search" bind:value={search} placeholder="Number, identity, text or reason"/></label><label>Phone<select aria-label="Filter phone" bind:value={phone}><option value="">All phones</option>{#each phones as p}<option value={String(p.id)}>{phoneLabel(p,subscribers)}</option>{/each}</select></label>
<label>Status<select aria-label="Filter status" bind:value={status}><option value="">All states</option>{#each states as [name,value]}<option value={String(value)}>{label(name)}</option>{/each}</select></label>
{#if screen==='sms'||screen==='calls'}<label>Direction<select aria-label="Filter direction" bind:value={direction}><option value="">All directions</option><option value="incoming">{screen==='sms'?'From handsets':'To handset'}</option><option value="outgoing">{screen==='sms'?'To handsets':'From handset'}</option></select></label>{/if}
{#if screen==='dispatch'}<label>Talkgroup<input inputmode="numeric" pattern={'[0-9]+'} bind:value={group}/></label><label>Network<input bind:value={network}/></label>{/if}
<label>From<input type="datetime-local" bind:value={from}/></label><label>Until<input type="datetime-local" bind:value={until}/></label><button class="primary">Apply filters</button><a href={href(screen)}>Clear filters</a>
<details class="advanced-filters"><summary>Run and session</summary><label>Run<input bind:value={run} placeholder="All runs"/></label><label>Session<input bind:value={session} placeholder="All sessions"/></label></details>
{#if query.record}<span class="note">Related to record #{query.record}</span>{/if}{#if query.imsi||query.recipient}<span class="note">Handset {query.imsi||query.recipient}</span>{/if}
</form>
