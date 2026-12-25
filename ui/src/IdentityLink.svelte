<script lang="ts">
import {IdentityKind,type Phone,type Subscriber} from './gen/operations_pb';
import {href} from './navigation';
import {phoneLabel} from './format';
let {value,phones=[],subscribers=[],number=false}:{value:string;phones?:Phone[];subscribers?:Subscriber[];number?:boolean}=$props();
let subscriber=$derived(subscribers.find(s=>number?s.phoneNumber.replace(/^\+/,'')===value.replace(/^\+/,''):s.imsi===value||s.identity===value));
let target=$derived(number?subscriber?.imsi:value);
let phone=$derived(target?phones.find(p=>p.identityKind===IdentityKind.IMSI&&p.identity===target)??phones.find(p=>p.imsi===target):undefined);
let text=$derived(phone?phoneLabel(phone,subscribers):subscriber?[subscriber.name,subscriber.phoneNumber].filter(Boolean).join(' · '):value||'Unknown');
</script>
{#if phone}<a href={href('phones',phone.id)} title={value}>{text}</a>{:else if subscriber}<a href={href('subscribers',subscriber.id)} title={value}>{text}</a>{:else}<span class="mono">{text}</span>{/if}
