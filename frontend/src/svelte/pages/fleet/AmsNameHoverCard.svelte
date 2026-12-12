<script lang="ts">
  import { api, type AMSUnit } from '../../../api/client';
  import { t } from '../../i18n';
  import { untrack, onMount, type Snippet } from 'svelte';
  import { inlineStyles } from './dom';

  let {
    ams,
    printerId,
    label,
    amsLabels,
    canEdit,
    onSaved,
    children,
  }: {
    ams: AMSUnit;
    printerId: number;
    label: string;
    amsLabels?: Record<number, string>;
    canEdit: boolean;
    onSaved: () => void;
    children: Snippet;
  } = $props();
  let isVisible = $state.raw(false);
  let position = $state.raw<'top' | 'bottom'>('top');
  let editValue = $state.raw('');
  let isSaving = $state.raw(false);
  let saveError = $state.raw<string | null>(null);
  let isInputFocused = $state.raw(false);
  const triggerRef: { current: HTMLDivElement | null } = { current: null };
  const cardRef: { current: HTMLDivElement | null } = { current: null };
  const timeoutRef: { current: ReturnType<typeof setTimeout> | null } = { current: null };
  $effect(() => {
    void [isVisible, amsLabels, ams.id];
    return untrack(() => {
      if (isVisible) {
        editValue = amsLabels?.[ams.id] ?? '';
        saveError = null;
        requestAnimationFrame(() => {
          if (triggerRef.current && cardRef.current) {
            const rect = triggerRef.current.getBoundingClientRect();
            const spaceAbove = rect.top - 56;
            const spaceBelow = window.innerHeight - rect.bottom;
            position =
              spaceAbove < cardRef.current.offsetHeight + 12 && spaceBelow > spaceAbove ? 'bottom' : 'top';
          }
        });
      }
    });
  });
  const handleMouseEnter = () => {
    if (timeoutRef.current) clearTimeout(timeoutRef.current);
    timeoutRef.current = setTimeout(() => (isVisible = true), 80);
  };
  const handleMouseLeave = () => {
    if (timeoutRef.current) clearTimeout(timeoutRef.current);
    if (!isInputFocused) {
      timeoutRef.current = setTimeout(() => (isVisible = false), 200);
    }
  };
  onMount(() => () => {
    if (timeoutRef.current) clearTimeout(timeoutRef.current);
  });
  const handleSave = async () => {
    if (!canEdit) return;
    isSaving = true;
    saveError = null;
    try {
      const trimmed = editValue.trim();
      if (trimmed) {
        await api.saveAmsLabel(printerId, ams.id, trimmed, ams.serial_number);
      } else {
        await api.deleteAmsLabel(printerId, ams.id, ams.serial_number);
      }
      onSaved();
      isVisible = false;
    } catch (err) {
      saveError = err instanceof Error ? err.message : String(err);
    } finally {
      isSaving = false;
    }
  };
  const handleClear = async () => {
    if (!canEdit) return;
    isSaving = true;
    saveError = null;
    try {
      await api.deleteAmsLabel(printerId, ams.id, ams.serial_number);
      onSaved();
      isVisible = false;
    } catch (err) {
      saveError = err instanceof Error ? err.message : String(err);
    } finally {
      isSaving = false;
    }
  };
</script>

<div
  role="group"
  onfocusin={handleMouseEnter}
  onfocusout={handleMouseLeave}
  bind:this={triggerRef.current}
  class="relative inline-block"
  onmouseenter={handleMouseEnter}
  onmouseleave={handleMouseLeave}
>
  {@render children?.()}

  {#if isVisible}<div
      role="group"
      onfocusin={handleMouseEnter}
      onfocusout={handleMouseLeave}
      bind:this={cardRef.current}
      class={`
            absolute left-0 z-50
            ${position === 'top' ? 'bottom-full mb-2' : 'top-full mt-2'}
            animate-in fade-in-0 zoom-in-95 duration-150
          `}
      style={inlineStyles({
        maxWidth: 'calc(100vw - 24px)',
      })}
      onmouseenter={handleMouseEnter}
      onmouseleave={handleMouseLeave}
    >
      <div
        class="w-52 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg shadow-xl overflow-hidden backdrop-blur-sm p-2.5 space-y-2"
      >
        <div class="text-[10px] uppercase tracking-wider text-bambu-gray font-medium">{label}</div>

        <div class="flex items-center justify-between gap-2">
          <span class="text-[10px] tracking-wide text-bambu-gray font-medium shrink-0">
            {$t('printers.amsPopup.serialNumber')}
          </span>
          <span class="text-[10px] text-white font-mono truncate">{ams.serial_number || '—'}</span>
        </div>

        <div class="flex items-center justify-between gap-2">
          <span class="text-[10px] tracking-wide text-bambu-gray font-medium shrink-0">
            {$t('printers.amsPopup.firmwareVersion')}
          </span>
          <span class="text-[10px] text-white font-mono truncate">{ams.sw_ver || '—'}</span>
        </div>

        <div class="space-y-1">
          <div class="flex items-center gap-2">
            <span class="text-[10px] text-bambu-gray font-medium shrink-0">
              {$t('printers.amsPopup.friendlyName')}
            </span>
            <div class="flex-1 h-[2px] bg-bambu-dark-tertiary/50"></div>
          </div>
          <input
            type="text"
            value={editValue}
            oninput={(e) => canEdit && (editValue = e.currentTarget.value)}
            onkeydown={(e) => e.key === 'Enter' && handleSave()}
            onfocus={() => (isInputFocused = true)}
            onblur={() => {
              isInputFocused = false;
              if (timeoutRef.current) clearTimeout(timeoutRef.current);
              timeoutRef.current = setTimeout(() => (isVisible = false), 200);
            }}
            placeholder={canEdit
              ? $t('printers.amsPopup.friendlyNamePlaceholder')
              : amsLabels?.[ams.id] || '—'}
            disabled={!canEdit}
            title={!canEdit ? $t('printers.amsPopup.noEditPermission') : undefined}
            class="w-full bg-bambu-dark border border-bambu-dark-tertiary rounded px-2 py-1 text-xs text-white placeholder-bambu-gray/60 focus:outline-none focus:border-bambu-green disabled:opacity-50 disabled:cursor-not-allowed"
            maxlength={100}
          />
          {#if canEdit}<div class="space-y-1">
              {#if saveError}<p class="text-[10px] text-red-700 dark:text-red-400 break-words">
                  {saveError}
                </p>{/if}
              <div class="flex gap-1 justify-end">
                <button
                  onclick={handleSave}
                  disabled={isSaving}
                  class="px-2 py-0.5 text-[10px] bg-bambu-green text-white rounded hover:bg-bambu-green/80 disabled:opacity-50"
                >
                  {$t('printers.amsPopup.save')}
                </button>
                {#if amsLabels?.[ams.id]}<button
                    onclick={handleClear}
                    disabled={isSaving}
                    class="px-2 py-0.5 text-[10px] bg-bambu-dark-tertiary text-bambu-gray rounded hover:bg-bambu-dark-tertiary/70 disabled:opacity-50"
                  >
                    {$t('printers.amsPopup.clear')}
                  </button>{/if}
              </div>
            </div>{/if}
        </div>
      </div>
    </div>{/if}
</div>
