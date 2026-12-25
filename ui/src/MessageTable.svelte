<script lang="ts">
import { href } from './navigation';
import { Direction, type Phone, type Subscriber, type L3Message } from './gen/operations_pb';
import { timestamp, phoneLabel } from './format';
let { messages, phones=[], subscribers=[] }: { messages: L3Message[]; phones?:Phone[]; subscribers?:Subscriber[] } = $props();
const time = (n: bigint) => timestamp(n,true);
</script>
<div class="table-scroll"><table><thead><tr><th>Time</th><th>Direction / channel</th><th>Message</th><th>Phone</th></tr></thead><tbody>
{#each messages as m (m.id)}<tr><td class="mono">{time(m.unixMs)}</td><td>{Direction[m.direction]}<small>{m.channel}</small></td><td><a href={href('messages',m.id)}>{m.name}</a><small>#{m.id.toString()} · slot {m.slotNumber}</small></td><td>{#if m.phoneId !== undefined}<a href={href('phones',m.phoneId)}>{phones.find(p=>p.id===m.phoneId)?phoneLabel(phones.find(p=>p.id===m.phoneId)!,subscribers):`Phone ${m.phoneId}`}</a>{:else}<span class="muted">Unassociated</span>{/if}</td></tr>
{:else}<tr><td colspan="4" class="empty">No messages match this view.</td></tr>{/each}
</tbody></table></div>
