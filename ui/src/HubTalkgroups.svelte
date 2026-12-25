<script lang="ts">
import { href } from './navigation';
import {onMount} from 'svelte';
import {client} from './client';
import {HubConnectionState,type HubTalkgroups as HubStatus} from './gen/operations_pb';
import Info from './Info.svelte';
const REFRESH_INTERVAL_MS=2000;
const MAX_LOCAL_GROUP_ID=0xFFFFFF;
const MAX_ENDPOINT_CHARACTERS=2048;
const MAX_CREDENTIAL_CHARACTERS=512;
let status=$state<HubStatus>(),endpoint=$state(''),credential=$state(''),error=$state(''),notice=$state(''),busy=$state(false),loading=false;
let localGroup=$state(1),hubGroup=$state('');
let initial=true,revision=0,loadFailed=false;
async function load(){
 if(loading)return;loading=true;
 const started=revision;
 try{const latest=await client.getHubTalkgroups({});if(started!==revision)return;status=latest;if(loadFailed){error='';loadFailed=false;}if(initial){endpoint=status.endpoint;initial=false;}if(!hubGroup&&status.groups.length)hubGroup=status.groups[0].id;}
 catch(cause){if(started===revision){error=String(cause);loadFailed=true;}}finally{loading=false;}
}
onMount(()=>{void load();const timer=setInterval(()=>void load(),REFRESH_INTERVAL_MS);return()=>clearInterval(timer);});
async function connect(event:SubmitEvent){
 event.preventDefault();busy=true;error='';notice='';revision++;
 try{status=await client.configureHubTalkgroups({enabled:true,endpoint,credential});revision++;credential='';notice='Hub connection saved.';}
 catch(cause){error=String(cause);}finally{busy=false;}
}
async function disconnect(){
 busy=true;error='';revision++;
 try{status=await client.configureHubTalkgroups({enabled:false,endpoint:status?.endpoint||'',credential:''});revision++;notice='Hub connection disabled. Mapped groups require the hub. Unmapped groups remain local.';}
 catch(cause){error=String(cause);}finally{busy=false;}
}
async function mapping(enabled=true,local=localGroup,hub=hubGroup){
 busy=true;error='';notice='';revision++;
 try{status=await client.setHubTalkgroupMapping({localGroupId:local,hubGroupId:hub,enabled});revision++;notice=enabled?'Shared talkgroup mapping saved.':'Mapping removed. This talkgroup now uses local arbitration.';}
 catch(cause){error=String(cause);}finally{busy=false;}
}
</script>
<section class="panel"><h2>Hub connection</h2><p>Connect this site to shared talkgroups. Local groups are shared only when you add a mapping below.</p>
{#if error}<p class="alert bad" role="alert">{error}</p>{/if}{#if notice}<p role="status">{notice}</p>{/if}
{#if status}<dl class="details"><dt>Control</dt><dd>{HubConnectionState[status.state]?.toLowerCase()||'Unknown'} · {status.detail}</dd><dt>Audio</dt><dd>{status.mediaReady?'Ready':'Not connected'}</dd></dl>{/if}
<form class="admin-form" onsubmit={connect}>
 <label>Hub control endpoint<input type="url" required maxlength={MAX_ENDPOINT_CHARACTERS} bind:value={endpoint} placeholder="http://192.0.2.1:7443"/></label>
 <label>Site PTT credential<input type="password" autocomplete="off" maxlength={MAX_CREDENTIAL_CHARACTERS} bind:value={credential} required={!status?.credentialSet} placeholder={status?.credentialSet?'Saved — leave blank to keep it':'Issue a credential on the hub’s site page'}/></label>
 <div class="toolbar"><button class="primary" disabled={busy}>Save and connect</button><button type="button" disabled={busy||!status||status.state===HubConnectionState.DISABLED} onclick={disconnect}>Disconnect hub</button></div>
</form></section>
<section class="panel"><h2>Shared talkgroup mappings <Info label="Shared talkgroup mappings" text="A mapping connects one local numeric talkgroup to a group owned by this hub. The hub grants permission to speak across all participating sites. Removing a mapping restores local arbitration. Disabling the connection does not turn mapped groups into local groups."/></h2>
<form class="admin-form" onsubmit={event=>{event.preventDefault();void mapping();}}>
 <label>Local talkgroup ID<input type="number" required min="1" max={MAX_LOCAL_GROUP_ID} step="1" bind:value={localGroup}/></label>
 <label>Hub talkgroup<select required bind:value={hubGroup}><option value="" disabled>Select a shared group</option>{#each status?.groups||[] as group}<option value={group.id}>{group.name}{group.isPublic?' · Public':' · Private'}</option>{/each}</select></label>
 <button class="primary" disabled={busy||!hubGroup||status?.state!==HubConnectionState.CONNECTED}>Add / update mapping</button>
</form>
<div class="table-scroll"><table><thead><tr><th>Local group</th><th>Hub group</th><th>Access</th><th>Current speaker</th><th></th></tr></thead><tbody>
{#each status?.mappings||[] as item (item.localGroupId)}{@const group=status?.groups.find(group=>group.id===item.hubGroupId)}<tr>
 <td>{item.localGroupId}</td><td>{group?.name||'Group unavailable'}<details><summary>Group ID</summary><span class="mono">{item.hubGroupId}</span></details></td>
 <td>{group?.joined?(group.canTransmit?'Listen and transmit':'Listen only'):'Not joined'}</td><td>{group?.speaker||'—'}</td>
 <td><button disabled={busy} onclick={()=>void mapping(false,item.localGroupId,item.hubGroupId)}>Remove mapping</button></td>
</tr>{:else}<tr><td colspan="5">No shared mappings. All talkgroups use local arbitration.</td></tr>{/each}
</tbody></table></div>
<p class="muted">Handsets must already be registered in the local talkgroup. Use PTT to listen or speak after mapping.</p><a href={href('dispatch')}>Open PTT →</a>
</section>
