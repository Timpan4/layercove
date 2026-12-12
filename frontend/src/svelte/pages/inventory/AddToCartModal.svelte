<script lang="ts">
  import Modal from '../../Modal.svelte';
  import { ShoppingCart, X } from '@lucide/svelte';
  import { t as translations } from '../../i18n';
  import { type SkuForecast } from './ForecastPanelTypes';

  let {
    forecast: f,
    onClose,
    onAdd,
  }: {
    forecast: SkuForecast;
    onClose: () => void;
    onAdd: (item: {
      material: string;
      subtype: string | null;
      brand: string | null;
      color_name: string | null;
      quantity_spools: number;
      note: string | null;
    }) => Promise<void>;
  } = $props();
  const t = $derived($translations);
  const label = $derived(
    [f.group.brand, f.group.material, f.group.subtype, f.group.colorName].filter(Boolean).join(' '),
  );
  let mode = $state.raw<'qty' | 'duration'>('qty');
  let qty = $state.raw('1');
  let durationDays = $state.raw('30');
  let note = $state.raw('');
  const spoolsForDuration = $derived.by(() => {
    if (!f.dailyRateG || f.dailyRateG <= 0) return null;
    const neededG = f.dailyRateG * Number(durationDays);
    const avgSpoolG =
      f.group.spools.length > 0
        ? f.group.spools.reduce((s, sp) => s + sp.label_weight, 0) / f.group.spools.length
        : 1000;
    return avgSpoolG > 0 ? Math.ceil(neededG / avgSpoolG) : null;
  });
  const finalQty = $derived(mode === 'qty' ? Number(qty) : (spoolsForDuration ?? 0));
  const days = $derived(Number(durationDays));
  const valid = $derived(
    Number.isInteger(finalQty) && finalQty >= 1 && finalQty <= 99 &&
    (mode === 'qty' || (Number.isInteger(days) && days >= 1 && days <= 365)),
  );
  let pending = $state(false);
  function close() {
    if (!pending) onClose();
  }
  async function submit(e: SubmitEvent) {
    e.preventDefault();
    if (pending || !valid) return;
    pending = true;
    try {
      await onAdd({
        material: f.group.material,
        subtype: f.group.subtype,
        brand: f.group.brand,
        color_name: f.group.colorName,
        quantity_spools: finalQty,
        note: note || null,
      });
    } finally {
      pending = false;
    }
  }
</script>

<Modal label={t('forecast.addToCartTitle')} {close} class="max-w-sm">
    <div class="flex items-center justify-between px-5 pt-5 pb-4 border-b border-bambu-dark-tertiary">
      <div class="flex items-center gap-2">
        <ShoppingCart class="w-5 h-5 text-bambu-green" />
        <h2 class="text-base font-semibold text-white">{t('forecast.addToCartTitle')}</h2>
      </div>
      <button
        aria-label={t('common.close')}
        onclick={close} disabled={pending}
        class="p-1 text-bambu-gray hover:text-white transition-colors"><X class="w-5 h-5" /></button
      >
    </div>
    <form onsubmit={submit} class="p-5">
      <fieldset disabled={pending} class="space-y-4">
      <div class="text-sm text-bambu-gray">{label}</div>
      <div class="flex bg-bambu-dark-tertiary rounded-lg p-0.5">
        <button
          type="button"
          onclick={() => (mode = 'qty')}
          class={`flex-1 py-1.5 text-xs font-medium rounded-md transition-colors ${mode === 'qty' ? 'bg-bambu-dark-secondary text-white shadow' : 'text-bambu-gray hover:text-white'}`}
        >
          {t('forecast.byQuantity')}
        </button>
        <button
          type="button"
          onclick={() => (mode = 'duration')}
          class={`flex-1 py-1.5 text-xs font-medium rounded-md transition-colors ${mode === 'duration' ? 'bg-bambu-dark-secondary text-white shadow' : 'text-bambu-gray hover:text-white'}`}
        >
          {t('forecast.byDuration')}
        </button>
      </div>
      {#if mode === 'qty'}<div class="space-y-1.5">
          <label for="forecast.numberOfSpools" class="text-xs text-bambu-gray"
            >{t('forecast.numberOfSpools')}</label
          >
          <input
            id="forecast.numberOfSpools"
            type="number"
            min={1}
            max={99}
            value={qty}
            oninput={(e) => (qty = e.currentTarget.value)}
            class="w-full px-3 py-2 bg-bambu-dark-tertiary border border-bambu-dark-tertiary rounded-lg text-white text-sm focus:outline-none focus:border-bambu-green"
          />
        </div>{:else}<div class="space-y-2">
          <div class="space-y-1.5">
            <label for="forecast.lastHowManyDays" class="text-xs text-bambu-gray"
              >{t('forecast.lastHowManyDays')}</label
            >
            <input
              id="forecast.lastHowManyDays"
              type="number"
              min={1}
              max={365}
              value={durationDays}
              oninput={(e) => (durationDays = e.currentTarget.value)}
              class="w-full px-3 py-2 bg-bambu-dark-tertiary border border-bambu-dark-tertiary rounded-lg text-white text-sm focus:outline-none focus:border-bambu-green"
            />
          </div>
          {#if f.dailyRateG !== null}<div
              class="flex items-center gap-2 px-3 py-2 bg-bambu-dark-tertiary/50 rounded-lg"
            >
              <span class="text-xs text-bambu-gray">≈</span>
              <span class="text-sm font-semibold text-bambu-green"
                >{t('forecast.spoolCount', { count: spoolsForDuration ?? 0 })}</span
              >
              <span class="text-xs text-bambu-gray">at {f.dailyRateG.toFixed(1)}g/day</span>
            </div>{:else}<div class="text-xs text-yellow-700 dark:text-yellow-400 px-1">
              {t('forecast.noUsageQty')}
            </div>{/if}
        </div>{/if}
      <div class="space-y-1.5">
        <label for="forecast.noteOptional" class="text-xs text-bambu-gray">{t('forecast.noteOptional')}</label
        >
        <input
          id="forecast.noteOptional"
          type="text"
          maxlength={200}
          value={note}
          oninput={(e) => (note = e.currentTarget.value)}
          placeholder={t('forecast.notePlaceholder')}
          class="w-full px-3 py-2 bg-bambu-dark-tertiary border border-bambu-dark-tertiary rounded-lg text-white text-sm placeholder:text-bambu-gray/40 focus:outline-none focus:border-bambu-green"
        />
      </div>
      <div class="flex items-center gap-3 pt-1">
        <button
          type="submit" disabled={!valid || pending}
          class="flex-1 py-2 bg-bambu-green text-white text-sm font-medium rounded-lg hover:bg-bambu-green/80 transition-colors"
        >
          {t('forecast.addNSpools', { count: finalQty })}
        </button>
        <button
          type="button"
          onclick={close} disabled={pending}
          class="px-4 py-2 text-sm text-bambu-gray hover:text-white border border-bambu-dark-tertiary rounded-lg transition-colors"
        >
          {t('forecast.cancel')}
        </button>
      </div>
      </fieldset>
    </form>
</Modal>
