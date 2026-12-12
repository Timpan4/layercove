<script lang="ts">
  import { Loader2 } from '@lucide/svelte';
  import Card from './Card.svelte';
  import { type Snippet } from 'svelte';

  let {
    title,
    icon: Icon,
    children,
  }: {
    title: string;
    icon: typeof Loader2;
    children: Snippet;
  } = $props();
</script>

<Card className="p-6">
  <div class="flex items-center gap-2 mb-4">
    <Icon class="w-5 h-5 text-bambu-green" />
    <h2 class="text-lg font-semibold text-white">{title}</h2>
  </div>
  {@render children()}
</Card>
