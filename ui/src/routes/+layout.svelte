<script lang="ts">
  import App from '../App.svelte';
  import '../console.css';

  let { children } = $props();
</script>

<App />
{@render children()}
