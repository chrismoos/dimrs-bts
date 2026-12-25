<script module lang="ts">
const trails=new Map<string,string[]>();
</script>
<script lang="ts">
import { goto } from '$app/navigation';
import {href,type Query} from './navigation';
const MAX_COUNTED_MATCHES=1000n;
let {screen,id,query,param='before',pageSize,next,total,count}:{screen:string;id?:bigint|string|number;query:Query;param?:string;pageSize?:number;next?:bigint|number;total:bigint;count:number}=$props();
let key=$derived(`${screen}/${id??''}/${param}`);
let current=$derived(query[param]||'');
let trail=$derived.by(()=>{if(!current)trails.delete(key);return trails.get(key)||[];});
let totalLabel=$derived(total>=MAX_COUNTED_MATCHES&&pageSize===undefined?`${MAX_COUNTED_MATCHES}+`:total.toString());
let start=$derived(pageSize===undefined?undefined:Number(current||0));
function go(cursor:string){void goto(href(screen,id,{...query,[param]:cursor}));}
function older(){if(next===undefined)return;if(pageSize===undefined)trails.set(key,[...trail,current]);go(String(next));}
function newer(){if(pageSize!==undefined){const offset=Math.max(0,Number(current)-pageSize);go(offset?String(offset):'');return;}const previous=[...trail];const cursor=previous.pop();trails.set(key,previous);go(cursor||'');}
function newest(){trails.delete(key);go('');}
</script>
{#if current||next!==undefined}<div class="pager"><button type="button" disabled={!current} onclick={newest}>Newest</button><button type="button" disabled={!current} onclick={newer}>← Newer</button><button type="button" disabled={next===undefined} onclick={older}>Older →</button><span class="muted">{#if start!==undefined}{count?`${start+1}–${start+count}`:'0'} of {totalLabel}{:else}{trail.length||!current?`Page ${trail.length+1} · `:''}{totalLabel} total{/if}</span></div>{/if}
