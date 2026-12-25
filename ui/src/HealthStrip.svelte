<script lang="ts">
import {Lifecycle,type Snapshot} from './gen/operations_pb';
import {timestamp,label} from './format';
let {snapshot,connected}:{snapshot:Snapshot;connected:boolean}=$props();
let running=$derived(snapshot.lifecycle===Lifecycle.RUNNING);
</script>
<div class="health-strip" aria-label="Operational health">
<span class:healthy={connected}><b>Console</b> {connected?'Connected':'Disconnected · data may be stale'}</span>
<span class:healthy={connected&&running}><b>BTS</b> {label(Lifecycle[snapshot.lifecycle]||'Unknown')}</span>
<span><b>Last decoded uplink</b> {timestamp(snapshot.lastUplinkUnixMs)}</span>
</div>
