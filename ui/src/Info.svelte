<script lang="ts">
let {label,text}:{label:string;text:string}=$props();
const id=$props.id();
let expanded=$state(false);
</script>
<span class="inline-info"><button type="button" class="metric-info" aria-label={`About ${label}`} aria-expanded={expanded} aria-describedby={id} onclick={()=>expanded=!expanded} onkeydown={(event)=>{if(event.key==='Escape'){expanded=false;event.currentTarget.blur();}}}><span aria-hidden="true">i</span></button><span {id} role="tooltip" class="info-text" class:opened={expanded}>{text}</span></span>
