<script lang="ts">
  import { Keyboard, X, ExternalLink } from '@lucide/svelte';
  import { t } from './i18n';
  import Modal from './Modal.svelte';

  let {
    items,
    close,
  }: {
    items: { label: string; external: boolean }[];
    close: () => void;
  } = $props();

  const groups = $derived([
    {
      title: 'Navigation',
      rows: items
        .slice(0, 9)
        .map((item, index) => [String(index + 1), (item.external ? 'Open ' : 'Go to ') + item.label]),
    },
    {
      title: 'Archives',
      rows: [
        ['/', 'Focus search'],
        ['U', 'Open upload modal'],
        ['Esc', 'Clear selection / blur input'],
        ['Right-click', 'Context menu on cards'],
      ],
    },
    {
      title: 'K-Profiles',
      rows: [
        ['R', 'Refresh profiles'],
        ['N', 'New profile'],
        ['Esc', 'Exit selection mode'],
      ],
    },
    { title: 'General', rows: [['?', 'Show this help']] },
  ]);
</script>

{#snippet keycap(key: string)}
  <kbd class="px-2 py-1 text-xs font-mono bg-bambu-dark border border-bambu-dark-tertiary rounded text-white">
    {key}
  </kbd>
{/snippet}

<Modal label="Keyboard Shortcuts" {close}>
  <div class="flex items-center justify-between p-4 border-b border-bambu-dark-tertiary">
    <div class="flex items-center gap-2">
      <Keyboard class="w-5 h-5 text-bambu-green" />
      <h2 class="text-xl font-semibold text-white">Keyboard Shortcuts</h2>
    </div>
    <button
      aria-label={$t('common.close')}
      onclick={close}
      class="text-bambu-gray hover:text-white transition-colors"
    >
      <X class="w-5 h-5" />
    </button>
  </div>
  <div class="p-4 space-y-6 max-h-[60vh] overflow-y-auto">
    {#each groups as group (group.title)}
      <div>
        <h3 class="text-sm font-medium text-bambu-gray mb-3">{group.title}</h3>
        <div class="space-y-2">
          {#each group.rows as [key, description], index (key)}
            <div class="flex items-center justify-between">
              <span class="text-white text-sm flex items-center gap-1.5">
                {description}
                {#if group.title === 'Navigation' && items[index].external}<ExternalLink
                    class="w-3 h-3 text-bambu-gray"
                  />{/if}
              </span>
              {@render keycap(key)}
            </div>
          {/each}
        </div>
      </div>
    {/each}
  </div>
  <div class="p-4 border-t border-bambu-dark-tertiary">
    <p class="text-xs text-bambu-gray text-center">Press {@render keycap('Esc')} or click outside to close</p>
  </div>
</Modal>
