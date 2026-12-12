<script lang="ts">
  import { type Snippet } from 'svelte';
  let {
    label,
    onClick,
    disabled,
    children,
  }: { label: string; onClick?: () => void; disabled?: boolean; children: Snippet } = $props();
</script>

<button
  type="button"
  aria-label={label}
  title={label}
  onclick={onClick}
  {disabled}
  class="lc-pressable flex min-h-10 min-w-10 items-center justify-center border border-transparent text-bambu-gray-light outline-none hover:bg-white/8 hover:text-white focus:ring-2 focus:ring-bambu-green disabled:cursor-not-allowed disabled:opacity-30"
>
  {@render children?.()}
</button>
