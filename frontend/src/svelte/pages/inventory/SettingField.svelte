<script lang="ts">
  import { t } from '../../i18n';
  const labelId = $props.id();
  import { Info, Edit2 } from '@lucide/svelte';

  let {
    label,
    hint,
    unit,
    editing,
    value,
    inputValue,
    onInputChange,
    onEdit,
    onSave,
    onCancel,
    isPending,
    saveLabel = 'Save',
    cancelLabel = 'Cancel',
  }: {
    label: string;
    hint: string;
    unit: string;
    editing: boolean;
    value: number;
    inputValue: string;
    onInputChange: (v: string) => void;
    onEdit: () => void;
    onSave: () => void;
    onCancel: () => void;
    isPending: boolean;
    saveLabel?: string;
    cancelLabel?: string;
  } = $props();
</script>

<div class="bg-bambu-dark-tertiary/40 rounded-lg p-3 space-y-1">
  <div class="flex items-center gap-1.5">
    <span id={labelId} class="text-xs font-medium text-white">{label}</span>
    <span title={hint}><Info class="w-3 h-3 text-bambu-gray/50" /></span>
  </div>
  {#if editing}<form
      class="flex items-center gap-2"
      onsubmit={(e) => {
        e.preventDefault();
        onSave();
      }}
    >
      <input aria-labelledby={labelId}
        type="number"
        min={0}
        max={365}
        value={inputValue}
        oninput={(e) => onInputChange(e.currentTarget.value)}
        class="w-20 px-2 py-1 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded text-sm text-white focus:outline-none focus:border-bambu-green"
        {@attach (node) => node.focus()}
        disabled={isPending}
      />
      <span class="text-xs text-bambu-gray">{unit}</span>
      <button
        type="submit"
        disabled={isPending}
        class="px-2 py-1 bg-bambu-green text-white text-xs rounded hover:bg-bambu-green/80 disabled:opacity-50"
        >{saveLabel}</button
      >
      <button
        type="button"
        onclick={onCancel}
        disabled={isPending}
        class="px-2 py-1 text-xs text-bambu-gray hover:text-white">{cancelLabel}</button
      >
    </form>{:else}<div class="flex items-center gap-2">
      <span class="text-lg font-semibold text-white">{value}</span>
      <span class="text-xs text-bambu-gray">{unit}</span>
      <button aria-label={`${$t('common.edit')} ${label}`} onclick={onEdit} class="p-1 text-bambu-gray hover:text-white rounded transition-colors"
        ><Edit2 class="w-3 h-3" /></button
      >
    </div>{/if}
</div>
