<script lang="ts">
  import type { Snippet } from 'svelte';
  let { className = '', children }: { className?: string; children: Snippet } = $props();
</script>

<div class={`p-6 ${className}`}>
  {@render children()}
</div>
