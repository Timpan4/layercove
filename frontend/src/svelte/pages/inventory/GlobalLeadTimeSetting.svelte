<script lang="ts">
  import { Info, Edit2 } from '@lucide/svelte';
  import { untrack } from 'svelte';
  import { t as translations } from '../../i18n';

  let { value, onSave }: { value: number; onSave: (v: number) => Promise<boolean> } = $props();
  const t = $derived($translations);
  let editing = $state.raw(false);
  let input = $state.raw(untrack(() => String(value)));
  let saving = $state(false);
  async function save() {
    if (saving) return;
    const v = parseInt(input, 10);
    if (isNaN(v) || v < 0) return;
    saving = true;
    try {
      if (await onSave(v)) editing = false;
    } finally {
      saving = false;
    }
  }
</script>

<div
  class="flex items-center gap-2 px-3 py-1.5 bg-bambu-dark-tertiary/40 rounded-lg border border-bambu-dark-tertiary text-xs text-bambu-gray"
>
  <Info class="w-3.5 h-3.5 flex-shrink-0" aria-label={t('forecast.globalLeadTimeHint')} />
  <span class="hidden sm:inline">{t('forecast.globalLeadTime')}:</span>
  {#if editing}<form
      class="flex items-center gap-1.5"
      onsubmit={(e) => {
        e.preventDefault();
        save();
      }}
    >
      <input
        type="number" disabled={saving}
        min={0}
        max={365}
        value={input}
        oninput={(e) => (input = e.currentTarget.value)}
        class="w-14 px-1.5 py-0.5 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded text-sm text-white focus:outline-none focus:border-bambu-green"
        {@attach (node) => node.focus()}
      />
      <span class="text-bambu-gray">d</span>
      <button
        type="submit" disabled={saving}
        class="px-2 py-0.5 bg-bambu-green text-white text-xs rounded hover:bg-bambu-green/80"
        >{t('forecast.save')}</button
      >
      <button type="button" disabled={saving} onclick={() => (editing = false)} class="text-xs text-bambu-gray hover:text-white"
        >✕</button
      >
    </form>{:else}<div class="flex items-center gap-1.5">
      <span class="font-semibold text-white">{value}d</span>
      <button
        onclick={() => {
          input = String(value);
          editing = true;
        }}
        class="p-0.5 text-bambu-gray hover:text-white rounded transition-colors"
      >
        <Edit2 class="w-3 h-3" />
      </button>
    </div>{/if}
</div>
