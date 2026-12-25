<script lang="ts">
import type {Metric} from './gen/operations_pb';
import Info from './Info.svelte';
import {metricHelp,metricLabel,metricUnit} from './metricHelp';
let {rows}:{rows:Metric[]}=$props();
function value(row:Metric){return row.number!==undefined?new Intl.NumberFormat('en-US',{maximumFractionDigits:4}).format(row.number):row.text||'—';}
</script>
<dl class="metrics">
{#each rows as row (row.name)}
 {@const help=metricHelp(row)}
 <div>
  <dt>{metricLabel(row)}{#if help}<Info label={metricLabel(row)} text={help}/>{/if}</dt>
  <dd class:unavailable={!!row.unavailableReason}>{row.unavailableReason?'Unavailable':value(row)} {#if !row.unavailableReason}<small>{metricUnit(row)}</small>{/if}</dd>
 </div>
{/each}
</dl>
