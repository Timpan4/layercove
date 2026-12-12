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
      title: $t('keyboardShortcuts.navigation'), navigation: true,
      rows: items
        .slice(0, 9)
        .map((item, index) => [String(index + 1), $t(item.external ? 'keyboardShortcuts.open' : 'keyboardShortcuts.goTo', { name: item.label })]),
    },
    {
      title: $t('keyboardShortcuts.archivesSection'),
      rows: [
        ['/', $t('keyboardShortcuts.shortcuts.focusSearch')],
        ['U', $t('keyboardShortcuts.shortcuts.openUploadModal')],
        ['Esc', $t('keyboardShortcuts.shortcuts.clearSelection')],
        [$t('keyboardShortcuts.rightClick'), $t('keyboardShortcuts.shortcuts.contextMenu')],
      ],
    },
    {
      title: $t('keyboardShortcuts.kProfilesSection'),
      rows: [
        ['R', $t('keyboardShortcuts.shortcuts.refreshProfiles')],
        ['N', $t('keyboardShortcuts.shortcuts.newProfile')],
        ['Esc', $t('keyboardShortcuts.shortcuts.exitSelectionMode')],
      ],
    },
    { title: $t('keyboardShortcuts.generalSection'), rows: [['?', $t('keyboardShortcuts.shortcuts.showHelp')]] },
  ]);
</script>

{#snippet keycap(key: string)}
  <kbd class="px-2 py-1 text-xs font-mono bg-bambu-dark border border-bambu-dark-tertiary rounded text-white">
    {key}
  </kbd>
{/snippet}

<Modal label={$t('keyboardShortcuts.title')} {close}>
  <div class="flex items-center justify-between p-4 border-b border-bambu-dark-tertiary">
    <div class="flex items-center gap-2">
      <Keyboard class="w-5 h-5 text-bambu-green" />
      <h2 class="text-xl font-semibold text-white">{$t('keyboardShortcuts.title')}</h2>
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
                {#if group.navigation && items[index].external}<ExternalLink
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
    <p class="text-xs text-bambu-gray text-center">{$t('keyboardShortcuts.footer')}</p>
  </div>
</Modal>
