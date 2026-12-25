<script lang="ts">
const COPIED_FEEDBACK_DURATION_MS=1500;
let {value,name='value'}:{value:string;name?:string}=$props();
let copied=$state(false);
async function copy(){try{await navigator.clipboard.writeText(value);copied=true;setTimeout(()=>copied=false,COPIED_FEEDBACK_DURATION_MS);}catch{copied=false;}}
</script>
<span class="copy-value"><span class="mono">{value||'—'}</span>{#if value}<button class="copy" type="button" aria-label={`Copy ${name}`} onclick={copy}>{copied?'Copied':'Copy'}</button>{/if}</span>
