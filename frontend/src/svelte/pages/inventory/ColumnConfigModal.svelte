<script lang="ts">
  import { dismissOutside } from './dialog';
  import { GripVertical, Eye, EyeOff, ChevronUp, ChevronDown, RotateCcw } from '@lucide/svelte';
  import Card from './Card.svelte';
  import CardContent from './CardContent.svelte';
  import Button from '../../Button.svelte';
  import { untrack } from 'svelte';
  import { t as translations } from '../../i18n';
  import { type ColumnConfigModalProps } from './ColumnConfigModalTypes';

  let { isOpen, onClose, columns, defaultColumns, onSave }: ColumnConfigModalProps = $props();
  const t = $derived($translations);
  let localColumns = $derived(isOpen ? columns.map((column) => ({ ...column })) : []);
  let draggedIndex = $state.raw<number | null>(null);
  let draggedIndexRef: number | null = null;
  let dialogRef = $state.raw<HTMLDivElement | null>(null);
  let returnFocusRef = $state.raw<HTMLElement | null>(null);

  $effect(() => {
    void isOpen;
    return untrack(() => {
      if (!isOpen) {
        returnFocusRef?.focus();
        returnFocusRef = null;
        return;
      }
      returnFocusRef = document.activeElement instanceof HTMLElement ? document.activeElement : null;
      const firstFocusable = dialogRef?.querySelector<HTMLElement>(
        'button:not(:disabled), [href], input:not(:disabled), select:not(:disabled), textarea:not(:disabled), [tabindex]:not([tabindex="-1"])',
      );
      firstFocusable?.focus();
    });
  });
  $effect(() => {
    if (!isOpen) return;
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        onClose();
        return;
      }
      if (e.key !== 'Tab') return;

      const dialog = dialogRef;
      if (!dialog) return;
      const focusable = Array.from(
        dialog.querySelectorAll<HTMLElement>(
          'button:not(:disabled), [href], input:not(:disabled), select:not(:disabled), textarea:not(:disabled), [tabindex]:not([tabindex="-1"])',
        ),
      ).filter((element) => element.getClientRects().length > 0);
      const first = focusable[0];
      const last = focusable[focusable.length - 1];
      const active = document.activeElement;

      if (!first) {
        e.preventDefault();
        dialog.focus();
      } else if (e.shiftKey && (active === first || !dialog.contains(active))) {
        e.preventDefault();
        last?.focus();
      } else if (!e.shiftKey && (active === last || !dialog.contains(active))) {
        e.preventDefault();
        first.focus();
      }
    };
    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  });
  const toggleVisibility = (index: number) => {
    localColumns = localColumns.map((col, i) => (i === index ? { ...col, visible: !col.visible } : col));
  };
  const moveColumn = (fromIndex: number, toIndex: number) => {
    if (toIndex < 0 || toIndex >= localColumns.length) return;

    const newColumns = [...localColumns];
    const [moved] = newColumns.splice(fromIndex, 1);
    newColumns.splice(toIndex, 0, moved);
    localColumns = newColumns;
  };
  const handleDragStart = (e: DragEvent, index: number) => {
    draggedIndexRef = index;
    draggedIndex = index;
    e.dataTransfer!.effectAllowed = 'move';
  };
  const handleDragOver = (e: DragEvent, index: number) => {
    e.preventDefault();
    e.dataTransfer!.dropEffect = 'move';
    const from = draggedIndexRef;
    if (from !== null && from !== index) {
      moveColumn(from, index);
      draggedIndexRef = index;
      draggedIndex = index;
    }
  };
  const handleDrop = (e: DragEvent) => {
    e.preventDefault();
  };
  const handleDragEnd = () => {
    draggedIndexRef = null;
    draggedIndex = null;
  };
  const resetToDefaults = () => {
    localColumns = defaultColumns.map((c) => ({ ...c }));
  };
  const handleSave = () => {
    onSave(localColumns);
    onClose();
  };
  const visibleCount = $derived(localColumns.filter((c) => c.visible).length);
</script>

{#if isOpen}<div
    bind:this={dialogRef}
    role="dialog"
    aria-modal="true"
    aria-labelledby="column-config-title"
    tabindex={-1}
    class="fixed inset-0 bg-black/50 flex items-center justify-center z-50 p-4"
    use:dismissOutside={onClose}
  >
    <Card
      className="w-full max-w-md max-h-[80vh] flex flex-col"
      onclick={(e: MouseEvent) => e.stopPropagation()}
    >
      <CardContent className="p-6 flex flex-col min-h-0">
        <h3 id="column-config-title" class="text-lg font-semibold text-white mb-2">
          {t('inventory.configureColumns')}
        </h3>
        <p class="text-sm text-bambu-gray mb-4">
          {t('inventory.configureColumnsDesc')}
          <span class="ml-2 text-bambu-gray/60">
            ({visibleCount}
            {t('inventory.of')}
            {localColumns.length}
            {t('inventory.visible')})
          </span>
        </p>

        <div class="space-y-1 overflow-y-auto flex-1 min-h-0 pr-1">
          {#each localColumns as column, index (column.id)}
            <div
              role="group"
              class={`flex items-center gap-2 p-2 rounded-lg border transition-colors ${
                draggedIndex === index
                  ? 'border-bambu-green bg-bambu-green/10'
                  : 'border-bambu-dark-tertiary bg-bambu-dark-tertiary/50'
              } ${!column.visible ? 'opacity-50' : ''}`}
              draggable="true"
              ondragstart={(e) => handleDragStart(e, index)}
              ondragover={(e) => handleDragOver(e, index)}
              ondrop={handleDrop}
              ondragend={handleDragEnd}
            >
              <div class="cursor-grab text-bambu-gray/50 hover:text-bambu-gray">
                <GripVertical class="w-4 h-4" />
              </div>

              <span class="flex-1 font-medium text-sm text-white">{column.label}</span>

              <div class="flex items-center gap-0.5">
                <button
                  onclick={() => moveColumn(index, index - 1)}
                  disabled={index === 0}
                  class="p-1 rounded text-bambu-gray hover:bg-bambu-dark-secondary disabled:opacity-30 disabled:cursor-not-allowed"
                  title={t('inventory.moveUp')}
                >
                  <ChevronUp class="w-4 h-4" />
                </button>
                <button
                  onclick={() => moveColumn(index, index + 1)}
                  disabled={index === localColumns.length - 1}
                  class="p-1 rounded text-bambu-gray hover:bg-bambu-dark-secondary disabled:opacity-30 disabled:cursor-not-allowed"
                  title={t('inventory.moveDown')}
                >
                  <ChevronDown class="w-4 h-4" />
                </button>
              </div>

              <button
                onclick={() => toggleVisibility(index)}
                class={`p-1.5 rounded transition-colors ${
                  column.visible
                    ? 'text-bambu-green hover:bg-bambu-green/10'
                    : 'text-bambu-gray/50 hover:bg-bambu-dark-secondary'
                }`}
                title={column.visible ? t('inventory.hideColumn') : t('inventory.showColumn')}
              >
                {#if column.visible}<Eye class="w-4 h-4" />{:else}<EyeOff class="w-4 h-4" />{/if}
              </button>
            </div>
          {/each}
        </div>

        <div class="flex items-center gap-3 mt-4 pt-4 border-t border-bambu-dark-tertiary">
          <Button variant="secondary" onclick={resetToDefaults} class="mr-auto">
            <RotateCcw class="w-4 h-4" />
            {t('inventory.reset')}
          </Button>
          <Button variant="secondary" onclick={onClose}>
            {t('inventory.cancel')}
          </Button>
          <Button onclick={handleSave}>
            {t('inventory.applyChanges')}
          </Button>
        </div>
      </CardContent>
    </Card>
  </div>{/if}
