<script lang="ts">
  import type { Snippet } from 'svelte';
  let { className = '', children }: { className?: string; children: Snippet } = $props();
</script>

<div class={`bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary card-shadow ${className}`}>
  {@render children()}
</div>
