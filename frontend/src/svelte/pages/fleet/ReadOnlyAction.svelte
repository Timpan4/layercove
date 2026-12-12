<script lang="ts">
  import { type Snippet } from 'svelte';

  let {
    children,
    onAction,
    primary = false,
    disabled = false,
  }: {
    children: Snippet;
    onAction: () => void;
    primary?: boolean;
    disabled?: boolean;
  } = $props();
</script>

<button
  type="button"
  {disabled}
  onclick={onAction}
  class={`lc-pressable inline-flex h-10 items-center justify-center gap-2 rounded-xl border px-3.5 text-sm font-semibold disabled:cursor-not-allowed disabled:opacity-45 ${primary ? 'border-bambu-green/70 bg-bambu-green text-white shadow-[0_10px_28px_rgba(124,80,255,0.2)]' : 'border-white/10 bg-white/5 text-white'}`}
>
  {@render children?.()}
</button>
