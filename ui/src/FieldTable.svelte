<script lang="ts">
let {value}:{value:unknown}=$props();
function flatten(value:unknown,prefix=''):[string,string][]{
 if(value===null||typeof value!=='object')return [[prefix||'Value',value===null?'None':String(value)]];
 return Object.entries(value).flatMap(([key,item])=>flatten(item,prefix?`${prefix}.${key}`:key));
}
let fields=$derived(flatten(value));
</script>
<div class="table-scroll"><table><thead><tr><th>Field</th><th>Value</th></tr></thead><tbody>{#each fields as [name,text]}<tr><td>{name}</td><td class="mono">{text}</td></tr>{/each}</tbody></table></div>
