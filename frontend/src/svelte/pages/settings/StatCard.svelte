<script lang="ts">
  import { Loader2 } from '@lucide/svelte';

  let {
    icon: Icon,
    label,
    value,
    subValue,
    color = 'text-bambu-green',
  }: {
    icon: typeof Loader2;
    label: string;
    value: string | number;
    subValue?: string;
    color?: string;
  } = $props();
</script>

<div class="flex items-start gap-3 p-4 bg-bambu-dark rounded-lg">
  <div class={`p-2 rounded-lg bg-bambu-dark-tertiary ${color}`}>
    <Icon class="w-5 h-5" />
  </div>
  <div class="flex-1 min-w-0">
    <p class="text-sm text-bambu-gray">{label}</p>
    <p class="text-lg font-semibold text-white truncate">{value}</p>
    {#if subValue}<p class="text-xs text-bambu-gray mt-0.5">{subValue}</p>{/if}
  </div>
</div>
