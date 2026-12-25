<script lang="ts">
import type { Subscriber, Phone } from './gen/operations_pb';
let {value=$bindable(''),subscribers,phones,name='Recipient IMSI'}:{value?:string;subscribers:Subscriber[];phones:Phone[];name?:string}=$props();
let search=$state('');
let manual=$state(false);
const routable=(imsi:string)=>/^\d{15}$/.test(imsi);
let choices=$derived([...new Map([
 ...phones.filter(p=>routable(p.imsi)).map(p=>[p.imsi,{imsi:p.imsi,name:p.subscriberName||p.imsi,extra:[p.identity,...p.imeis].join(' ')}] as const),
 ...subscribers.filter(s=>routable(s.imsi)).map(s=>[s.imsi,{imsi:s.imsi,name:[s.name,s.phoneNumber].filter(Boolean).join(' · '),extra:[s.identity,...phones.filter(p=>p.imsi===s.imsi).flatMap(p=>p.imeis)].join(' ')}] as const),
]).values()].filter(p=>`${p.name} ${p.imsi} ${p.extra}`.toLowerCase().includes(search.toLowerCase())));
</script>
<div class="recipient-picker"><label>Find recipient<input type="search" bind:value={search} placeholder="Name, number, IMSI or IMEI"/></label><label>Handset<select aria-label="Choose handset" required={!manual&&choices.length>0} bind:value><option value="">Select a handset</option>{#if value&&!choices.some(p=>p.imsi===value)}<option value={value}>{value}</option>{/if}{#each choices as phone}<option value={phone.imsi}>{phone.name} · {phone.imsi}</option>{/each}</select></label><button type="button" class="copy" onclick={()=>manual=!manual}>{manual?'Hide manual identity':'Enter IMSI manually'}</button>{#if manual||!choices.length}<label>{name}<input aria-label={name} required pattern={'[0-9]{15}'} maxlength="15" bind:value/></label>{:else}<input aria-label={name} type="hidden" {value}/>{/if}</div>
