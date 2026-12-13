<script lang="ts">
  import {
    X,
    Search,
    GitCompare,
    ArrowRight,
    Equal,
    Minus as MinusIcon,
    Plus as PlusIcon,
  } from '@lucide/svelte';
  import { type TFunction, type DiffEntry } from './profiles';
  import Card from './Card.svelte';
  import CardContent from './CardContent.svelte';
  let {
    onClose,
    leftPreset,
    rightPreset,
    leftLabel,
    rightLabel,
    t,
  }: {
    onClose: () => void;
    leftPreset: Record<string, unknown>;
    rightPreset: Record<string, unknown>;
    leftLabel: string;
    rightLabel: string;
    t: TFunction;
  } = $props();
  let filterMode = $state<'changes' | 'all'>('changes');
  let searchQuery = $state('');
  // Calculate diff
  const diffEntries = $derived.by(() => {
    const allKeys = new Set([...Object.keys(leftPreset), ...Object.keys(rightPreset)]);
    const entries: DiffEntry[] = [];

    for (const key of allKeys) {
      // Skip internal fields
      if (key === 'inherits' || key === 'version') continue;

      const leftVal = leftPreset[key];
      const rightVal = rightPreset[key];
      const leftExists = key in leftPreset;
      const rightExists = key in rightPreset;

      let status: DiffEntry['status'];
      if (!leftExists && rightExists) {
        status = 'added';
      } else if (leftExists && !rightExists) {
        status = 'removed';
      } else if (JSON.stringify(leftVal) !== JSON.stringify(rightVal)) {
        status = 'changed';
      } else {
        status = 'same';
      }

      entries.push({ key, left: leftVal, right: rightVal, status });
    }

    return entries.sort((a, b) => {
      // Sort by status (changed first, then added, removed, same)
      const statusOrder = { changed: 0, added: 1, removed: 2, same: 3 };
      if (statusOrder[a.status] !== statusOrder[b.status]) {
        return statusOrder[a.status] - statusOrder[b.status];
      }
      return a.key.localeCompare(b.key);
    });
  });
  // Filter entries
  const filteredEntries = $derived.by(() => {
    let entries = [...diffEntries];
    if (filterMode === 'changes') {
      entries = entries.filter((e) => e.status !== 'same');
    }
    if (searchQuery) {
      const q = searchQuery.toLowerCase();
      entries = entries.filter(
        (e) =>
          e.key.toLowerCase().includes(q) ||
          String(e.left).toLowerCase().includes(q) ||
          String(e.right).toLowerCase().includes(q),
      );
    }
    return entries;
  });
  // Stats
  const stats = $derived.by(() => {
    return {
      added: diffEntries.filter((e) => e.status === 'added').length,
      removed: diffEntries.filter((e) => e.status === 'removed').length,
      changed: diffEntries.filter((e) => e.status === 'changed').length,
      same: diffEntries.filter((e) => e.status === 'same').length,
    };
  });
  const formatValue = (val: unknown): string => {
    if (val === undefined) return '—';
    if (val === null) return 'null';
    if (Array.isArray(val)) {
      // Show arrays more cleanly
      if (val.length === 0) return '[]';
      if (val.length === 1) return String(val[0]);
      return val.join(', ');
    }
    if (typeof val === 'object') return JSON.stringify(val);
    // Handle strings - truncate long ones and clean up escaped chars
    const str = String(val);
    // Check if it looks like G-code or multi-line content
    if (str.includes('\\n') || str.length > 100) {
      // Count lines and show summary
      const lines = str.split('\\n').length;
      if (lines > 1) {
        return `[${lines} lines of G-code/script]`;
      }
      if (str.length > 100) {
        return str.substring(0, 100) + '…';
      }
    }
    return str;
  };
  // Handle Escape key
  $effect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  });
</script>

<div class="fixed inset-0 bg-black/70 flex items-center justify-center z-50 p-4">
  <Card className="w-full max-w-4xl max-h-[85vh] flex flex-col overflow-hidden">
    <CardContent className="p-0 flex flex-col min-h-0 flex-1">
      <div class="flex-shrink-0 flex items-center justify-between p-4 border-b border-bambu-dark-tertiary">
        <h2 class="text-lg font-semibold text-white flex items-center gap-2">
          <GitCompare class="w-5 h-5 text-blue-600 dark:text-blue-400" />
          {t('profiles.diff.title')}
        </h2>
        <button onclick={onClose} class="text-bambu-gray hover:text-white"> <X class="w-5 h-5" /> </button>
      </div>
      <div class="flex-shrink-0 grid grid-cols-2 gap-4 p-4 border-b border-bambu-dark-tertiary bg-bambu-dark">
        <div class="text-center">
          <span class="text-sm text-bambu-gray">{t('profiles.diff.left')}</span>
          <p class="text-white font-medium truncate">{leftLabel}</p>
        </div>
        <div class="text-center">
          <span class="text-sm text-bambu-gray">{t('profiles.diff.right')}</span>
          <p class="text-white font-medium truncate">{rightLabel}</p>
        </div>
      </div>
      <div class="flex-shrink-0 flex items-center justify-between p-4 border-b border-bambu-dark-tertiary">
        <div class="flex items-center gap-4 text-sm">
          <span class="flex items-center gap-1 text-green-700 dark:text-green-400">
            <PlusIcon class="w-3.5 h-3.5" />
            {stats.added}
            {t('profiles.diff.added')}
          </span>
          <span class="flex items-center gap-1 text-red-700 dark:text-red-400">
            <MinusIcon class="w-3.5 h-3.5" />
            {stats.removed}
            {t('profiles.diff.removed')}
          </span>
          <span class="flex items-center gap-1 text-amber-700 dark:text-amber-400">
            <ArrowRight class="w-3.5 h-3.5" />
            {stats.changed}
            {t('profiles.diff.changed')}
          </span>
          <span class="flex items-center gap-1 text-bambu-gray">
            <Equal class="w-3.5 h-3.5" />
            {stats.same}
            {t('profiles.diff.same')}
          </span>
        </div>
        <div class="flex items-center gap-3">
          <div class="relative">
            <Search class="absolute left-2 top-1/2 -translate-y-1/2 w-4 h-4 text-bambu-gray" />
            <input
              type="text"
              value={searchQuery}
              oninput={(e) => (searchQuery = e.currentTarget.value)}
              placeholder={t('profiles.diff.searchFields')}
              class="pl-8 pr-3 py-1.5 bg-bambu-dark border border-bambu-dark-tertiary rounded text-white text-sm focus:border-bambu-green focus:outline-none w-48"
            />
          </div>
          {#if stats.same > 0}
            <div class="flex rounded overflow-hidden border border-bambu-dark-tertiary">
              <button
                onclick={() => (filterMode = 'changes')}
                class={`px-3 py-1.5 text-sm transition-colors ${
                  filterMode === 'changes'
                    ? 'bg-bambu-green text-white'
                    : 'bg-bambu-dark text-bambu-gray hover:text-white'
                }`}
              >
                {t('profiles.diff.changes')}
              </button>
              <button
                onclick={() => (filterMode = 'all')}
                class={`px-3 py-1.5 text-sm transition-colors ${
                  filterMode === 'all'
                    ? 'bg-bambu-green text-white'
                    : 'bg-bambu-dark text-bambu-gray hover:text-white'
                }`}
              >
                {t('common.all')}
              </button>
            </div>
          {/if}
        </div>
      </div>
      <div class="flex-1 min-h-0 overflow-y-auto">
        {#if filteredEntries.length === 0}
          <div class="text-center py-12 text-bambu-gray">
            <Equal class="w-12 h-12 mx-auto mb-4 opacity-30" />
            <p>
              {filterMode === 'changes' ? t('profiles.diff.noDifferences') : t('profiles.diff.noFieldsMatch')}
            </p>
          </div>
        {:else}
          <table class="w-full">
            <thead class="sticky top-0 bg-bambu-dark-secondary">
              <tr class="text-sm text-bambu-gray border-b border-bambu-dark-tertiary">
                <th class="text-left p-3 w-1/3">{t('profiles.diff.field')}</th>
                <th class="text-left p-3 w-1/3">{leftLabel}</th>
                <th class="text-left p-3 w-1/3">{rightLabel}</th>
              </tr>
            </thead>
            <tbody>
              {#each filteredEntries as entry (entry.key)}{@const bgClass = {
                  added: 'bg-green-500/10',
                  removed: 'bg-red-500/10',
                  changed: 'bg-amber-500/10',
                  same: '',
                }[entry.status]}
                {@const Icon = { added: PlusIcon, removed: MinusIcon, changed: ArrowRight, same: Equal }[
                  entry.status
                ]}
                <tr class={`border-b border-bambu-dark-tertiary ${bgClass}`}>
                  <td class="p-3">
                    <div class="flex items-center gap-2">
                      <Icon
                        class={'w-3.5 h-3.5 ' +
                          {
                            added: 'text-green-600 dark:text-green-400',
                            removed: 'text-red-600 dark:text-red-400',
                            changed: 'text-amber-600 dark:text-amber-400',
                            same: 'text-bambu-gray-dark',
                          }[entry.status]}
                      /> <span class="text-sm text-white font-mono">{entry.key}</span>
                    </div>
                  </td>
                  <td class="p-3">
                    <span
                      class={`text-sm font-mono break-all ${
                        entry.status === 'removed'
                          ? 'text-red-700 dark:text-red-300'
                          : entry.status === 'changed'
                            ? 'text-white'
                            : 'text-bambu-gray'
                      }`}
                    >
                      {formatValue(entry.left)}
                    </span>
                  </td>
                  <td class="p-3">
                    <span
                      class={`text-sm font-mono break-all ${
                        entry.status === 'added'
                          ? 'text-green-700 dark:text-green-300'
                          : entry.status === 'changed'
                            ? 'text-white'
                            : 'text-bambu-gray'
                      }`}
                    >
                      {formatValue(entry.right)}
                    </span>
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        {/if}
      </div>
    </CardContent>
  </Card>
</div>
