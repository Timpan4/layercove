<script lang="ts">
  let { step, labels }: { step: 'tare' | 'weight'; labels: { tare: string; weight: string } } = $props();
</script>

<div class="flex flex-col items-center w-16 shrink-0 pt-1">
  <div
    class={`flex items-center justify-center w-7 h-7 rounded-full text-xs font-bold ${
      step === 'tare' ? 'bg-green-600 text-white' : 'bg-green-600/20 text-green-400'
    }`}
  >
    {#if step === 'weight'}<svg
        class="w-3.5 h-3.5"
        fill="none"
        viewBox="0 0 24 24"
        stroke="currentColor"
        stroke-width={3}
      >
        <path stroke-linecap="round" stroke-linejoin="round" d="M5 13l4 4L19 7" />
      </svg>{:else}{'1'}{/if}
  </div>
  <span class={`text-[10px] mt-0.5 ${step === 'tare' ? 'text-green-400 font-medium' : 'text-green-400/60'}`}>
    {labels.tare}
  </span>

  <div class={`w-px h-5 my-1 ${step === 'weight' ? 'bg-green-600/40' : 'bg-zinc-700'}`}></div>

  <div
    class={`flex items-center justify-center w-7 h-7 rounded-full text-xs font-bold ${
      step === 'weight' ? 'bg-green-600 text-white' : 'bg-zinc-700 text-zinc-500'
    }`}
  >
    2
  </div>
  <span class={`text-[10px] mt-0.5 ${step === 'weight' ? 'text-green-400 font-medium' : 'text-zinc-600'}`}>
    {labels.weight}
  </span>
</div>
