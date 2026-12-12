<script lang="ts">
  import type { Snippet } from 'svelte';
  let { children, className = '' }: { children: Snippet; className?: string } = $props();
</script>

<div class="px-6 py-4 border-b border-bambu-dark-tertiary {className}">{@render children()}</div>
