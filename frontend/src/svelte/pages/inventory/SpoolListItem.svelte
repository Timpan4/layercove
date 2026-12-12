<script lang="ts">
  import { type InventorySpool } from '../../../api/client';
  import { getSwatchStyle } from '../../../utils/colors';
  import { styles } from './styles';

  let {
    spool,
    selected,
    showTag,
    onClick,
  }: {
    spool: InventorySpool;
    selected: boolean;
    showTag: boolean;
    onClick: () => void;
  } = $props();
  const remaining = $derived(Math.max(0, spool.label_weight - spool.weight_used));
  const pct = $derived(spool.label_weight > 0 ? Math.round((remaining / spool.label_weight) * 100) : 0);
</script>

<button
  onclick={onClick}
  class={`w-full flex items-center gap-3 p-3 rounded-lg text-left transition-colors ${
    selected
      ? 'bg-bambu-green/15 border border-bambu-green/50'
      : 'bg-bambu-dark-secondary hover:bg-bambu-dark-tertiary border border-transparent'
  }`}
>
  <div
    class="w-8 h-8 rounded-full shrink-0 border border-white/10"
    use:styles={spool.rgba ? getSwatchStyle(spool.rgba) : { backgroundColor: '#666' }}
  ></div>

  <div class="flex-1 min-w-0">
    <div class="flex items-center gap-2">
      <span class="text-sm font-medium text-white truncate">
        {spool.brand ? `${spool.brand} ` : ''}{spool.material}{spool.subtype ? ` ${spool.subtype}` : ''}
      </span>
      <span class="text-[10px] font-mono text-zinc-500 shrink-0">#{spool.id}</span>
    </div>
    <div class="flex items-center gap-2 text-xs text-zinc-400">
      {#if spool.color_name}<span>{spool.color_name}</span>{/if}
      <span>{remaining}g / {spool.label_weight}g ({pct}%)</span>
    </div>
    {#if showTag && spool.tag_uid}<div class="text-xs text-zinc-500 mt-0.5 font-mono">
        {spool.tag_uid}
      </div>{/if}
  </div>

  {#if selected}<svg class="w-5 h-5 text-bambu-green shrink-0" fill="currentColor" viewBox="0 0 20 20">
      <path
        fill-rule="evenodd"
        d="M16.707 5.293a1 1 0 010 1.414l-8 8a1 1 0 01-1.414 0l-4-4a1 1 0 011.414-1.414L8 12.586l7.293-7.293a1 1 0 011.414 0z"
        clip-rule="evenodd"
      />
    </svg>{/if}
</button>
