<script lang="ts">
  import { ArrowLeft, ArrowRight } from '@lucide/svelte';
  import { type PrototypeVariant, variants } from './PrintersPagePrototypeData';

  let {
    current,
    onChange,
    stateLabel,
  }: {
    current: PrototypeVariant;
    onChange: (variant: PrototypeVariant) => void;
    stateLabel: string;
  } = $props();
  const index = $derived(variants.findIndex((variant) => variant.key === current));
  const cycle = (direction: -1 | 1) =>
    onChange(variants[(index + direction + variants.length) % variants.length].key);
  $effect(() => {
    return (() => {
      const handleKeyDown = (event: KeyboardEvent) => {
        const target = event.target as HTMLElement | null;
        if (target?.matches('input, textarea, select, [contenteditable="true"]')) return;
        if (event.key === 'ArrowLeft') cycle(-1);
        if (event.key === 'ArrowRight') cycle(1);
      };
      window.addEventListener('keydown', handleKeyDown);
      return () => window.removeEventListener('keydown', handleKeyDown);
    })();
  });
</script>

<div
  class="lc-switcher fixed bottom-5 left-1/2 z-[100] flex -translate-x-1/2 items-center gap-1 rounded-2xl border border-white/15 bg-[#17151d]/90 p-1.5 text-white shadow-[0_22px_60px_rgba(0,0,0,0.45)] backdrop-blur-2xl"
  role="group"
  aria-label="Prototype variants"
>
  <button
    type="button"
    onclick={() => cycle(-1)}
    class="lc-pressable flex h-9 w-9 items-center justify-center rounded-xl text-bambu-gray hover:bg-white/10 hover:text-white"
    aria-label="Previous variant"
  >
    <ArrowLeft class="h-4 w-4" />
  </button>
  <div class="min-w-[13rem] px-2 text-center">
    <div class="text-xs font-semibold">
      <span class="text-bambu-green">{current.toUpperCase()}</span> · {variants[index].name}
    </div>
    <div class="mt-0.5 text-[0.625rem] text-bambu-gray">{stateLabel}</div>
  </div>
  <button
    type="button"
    onclick={() => cycle(1)}
    class="lc-pressable flex h-9 w-9 items-center justify-center rounded-xl text-bambu-gray hover:bg-white/10 hover:text-white"
    aria-label="Next variant"
  >
    <ArrowRight class="h-4 w-4" />
  </button>
</div>
