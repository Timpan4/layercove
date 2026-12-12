<script lang="ts">
  let {
    label,
    value,
    onChange,
    disabled,
    t,
  }: {
    label: string;
    value: boolean | 'unchanged';
    onChange: (val: boolean | 'unchanged') => void;
    disabled?: boolean;
    t: (key: string) => string;
  } = $props();
</script>

<div class={`flex items-center justify-between py-1 ${disabled ? 'opacity-50' : ''}`}>
  <span class="text-sm text-bambu-gray">{label}</span>
  <div class="flex items-center gap-1 bg-bambu-dark rounded-lg p-0.5">
    <button
      onclick={() => onChange('unchanged')}
      {disabled}
      class={`px-2 py-1 text-xs rounded ${value === 'unchanged' ? 'bg-bambu-dark-tertiary text-white' : 'text-bambu-gray hover:text-white'} disabled:cursor-not-allowed`}
    >
      —
    </button>
    <button
      onclick={() => onChange(false)}
      {disabled}
      class={`px-2 py-1 text-xs rounded ${value === false ? 'bg-red-100 dark:bg-red-500/20 text-red-700 dark:text-red-400' : 'text-bambu-gray hover:text-white'} disabled:cursor-not-allowed`}
    >
      {t('common.off')}
    </button>
    <button
      onclick={() => onChange(true)}
      {disabled}
      class={`px-2 py-1 text-xs rounded ${value === true ? 'bg-bambu-green/20 text-bambu-green' : 'text-bambu-gray hover:text-white'} disabled:cursor-not-allowed`}
    >
      {t('common.on')}
    </button>
  </div>
</div>
