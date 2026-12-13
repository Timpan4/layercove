<script lang="ts">
  import { Edit2, Printer, Copy } from '@lucide/svelte';
  import { type InventorySpool } from '../../../api/client';
  import { buildFilamentBackground } from '../../../components/filamentSwatchHelpers';
  import { resolveSpoolColorName } from './catalog';
  import { styles } from './styles';
  import { formatWeight } from './InventoryPageTypes';

  let {
    spool,
    remaining,
    pct,
    onClick,
    onPrintLabel,
    onCopy,
    t,
  }: {
    spool: InventorySpool;
    remaining: number;
    pct: number;
    onClick: () => void;
    onPrintLabel?: () => void;
    onCopy?: () => void;
    t: (key: string, opts?: Record<string, unknown>) => string;
  } = $props();
  const bannerStyle = $derived(
    buildFilamentBackground({
      rgba: spool.rgba,
      extraColors: spool.extra_colors,
      effectType: spool.effect_type,
      subtype: spool.subtype,
      effectSize: 'card',
    }),
  );
</script>

<div
  {@attach (node) => {
    function edit(event: MouseEvent) {
      if (!(event.target instanceof Element && event.target.closest('button'))) onClick();
    }
    node.addEventListener('click', edit);
    return () => node.removeEventListener('click', edit);
  }}
  class={`bg-bambu-dark-secondary rounded-lg overflow-hidden border border-bambu-dark-tertiary hover:border-bambu-green transition-colors cursor-pointer ${spool.archived_at ? 'opacity-50' : ''}`}
>
  <div class="h-14 flex items-center justify-center" use:styles={bannerStyle}>
    <span class="bg-white/90 text-gray-800 px-3 py-0.5 rounded-full text-sm font-medium">
      {resolveSpoolColorName(spool.color_name, spool.rgba) || '-'}
    </span>
    {#if onCopy}<button
        type="button"
        onclick={(e) => {
          e.stopPropagation();
          onCopy();
        }}
        class="p-1.5 bg-black/20 hover:bg-black/40 text-white rounded-full transition-colors"
        title={t('inventory.copySpool')}
      >
        <Copy class="w-3.5 h-3.5" />
      </button>{/if}
  </div>
  <div class="p-4 space-y-3">
    <div class="flex items-start justify-between gap-2">
      <div>
        <h3 class="font-semibold text-white">
          {spool.material}{spool.subtype ? ` ${spool.subtype}` : ''}
        </h3>
        <p class="text-sm text-bambu-gray">{spool.brand || '-'}</p>
      </div>
      <div class="flex items-center gap-1">
        <button
          type="button"
          onclick={(e) => {
            e.stopPropagation();
            onClick();
          }}
          class="p-1 text-bambu-gray hover:text-white rounded transition-colors"
          title={t('common.edit')}
          aria-label={t('common.edit')}
        >
          <Edit2 class="w-4 h-4" />
        </button>
        {#if onPrintLabel}<button
            onclick={(e) => {
              e.stopPropagation();
              onPrintLabel();
            }}
            class="p-1 text-bambu-gray hover:text-white rounded transition-colors"
            title={t('inventory.labels.printOne')}
            aria-label={t('inventory.labels.printOne')}
          >
            <Printer class="w-4 h-4" />
          </button>{/if}
        <span class="text-xs font-mono text-bambu-gray bg-bambu-dark-tertiary px-2 py-1 rounded">
          #{spool.id}
        </span>
      </div>
    </div>
    <div>
      <div class="flex justify-between text-xs text-bambu-gray mb-1">
        <span>{t('inventory.remaining')}</span>
        <span>{Math.round(pct)}%</span>
      </div>
      <div class="flex items-center gap-2">
        <div class="flex-1 h-2 bg-bambu-dark-tertiary rounded-full overflow-hidden">
          <div
            class={`h-full rounded-full ${pct > 50 ? 'bg-bambu-green' : pct > 20 ? 'bg-yellow-500' : 'bg-red-500'}`}
            use:styles={{ width: `${Math.min(pct, 100)}%` }}
          ></div>
        </div>
        <span class="text-xs text-bambu-gray min-w-[40px] text-right">
          {Math.round(remaining)}g
        </span>
      </div>
    </div>
    <div class="grid grid-cols-2 gap-2 text-xs">
      <div>
        <span class="text-bambu-gray/60">{t('inventory.labelWeight')}: </span>
        <span class="text-bambu-gray">{formatWeight(spool.label_weight)}</span>
      </div>
      <div>
        <span class="text-bambu-gray/60">{t('inventory.weightUsed')}: </span>
        <span class="text-bambu-gray">
          {spool.weight_used > 0 ? formatWeight(spool.weight_used) : '-'}
        </span>
      </div>
    </div>
    {#if spool.note}<div
        class="text-xs text-bambu-gray/60 pt-2 border-t border-bambu-dark-tertiary truncate"
        title={spool.note}
      >
        {spool.note}
      </div>{/if}
  </div>
</div>
