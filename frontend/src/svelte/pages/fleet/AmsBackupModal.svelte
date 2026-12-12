<script lang="ts">
  import { backdrop } from './dom';

  import { X } from '@lucide/svelte';
  import Toggle from './Toggle.svelte';
  import { computeBackupGroups } from '../../../utils/amsHelpers';
  import { type AmsBackupModalProps } from './AmsBackupModalData';
  import BackupRing from './BackupRing.svelte';
  import { t } from '../../i18n';
  import { untrack } from 'svelte';
  import { inlineStyles } from './dom';

  let {
    isOpen,
    state,
    amsUnits,
    amsExtruderMap,
    isDualNozzle,
    canToggle,
    pending,
    onToggle,
    onClose,
  }: AmsBackupModalProps = $props();
  $effect(() => {
    void [isOpen, onClose];
    return untrack(() => {
      if (!isOpen) return;
      const onKey = (e: KeyboardEvent) => {
        if (e.key === 'Escape') {
          e.stopPropagation();
          onClose();
        }
      };
      window.addEventListener('keydown', onKey);
      return () => window.removeEventListener('keydown', onKey);
    });
  });
  const modalBg = 'var(--bg-secondary)';
  const sectionBg = 'var(--bg-primary)';
  const borderColor = 'var(--border-color)';
  const textPrimary = 'var(--text-primary)';
  const textSecondary = 'var(--text-secondary)';
  const effectiveDualNozzle = $derived(
    (() => {
      if (!isDualNozzle) return false;
      if (!amsExtruderMap) return false;
      const distinctValues = new Set<number>();
      for (const ams of amsUnits || []) {
        const raw = amsExtruderMap[String(ams.id)];
        if (raw === undefined) continue;
        distinctValues.add(Number(raw));
        if (distinctValues.size > 1) return true;
      }
      return false;
    })(),
  );
  const groups = $derived(computeBackupGroups(amsUnits, amsExtruderMap, effectiveDualNozzle));
  const trayCountByAms = $derived(
    new Map<number, number>((amsUnits || []).map((u) => [u.id, u.tray.length])),
  );
  const pairs = $derived(groups.filter((g) => g.members.length >= 2));
  const isOn = $derived(state === true);
  const isUnknown = $derived(state === null);
</script>

{#if !!isOpen}<div
    class="fixed inset-0 bg-black/50 flex items-center justify-center z-50 p-4"
    use:backdrop={onClose}
    data-testid="ams-backup-modal"
  >
    <div
      class="rounded-xl w-full max-w-2xl max-h-[90vh] overflow-hidden shadow-xl flex flex-col"
      style={inlineStyles({
        backgroundColor: modalBg,
      })}
      role="dialog"
      aria-modal="true"
      aria-labelledby="ams-backup-modal-title"
    >
      <div
        class="flex items-center justify-between px-5 py-3 border-b"
        style={inlineStyles({
          borderColor,
        })}
      >
        <h2
          id="ams-backup-modal-title"
          class="text-base font-semibold"
          style={inlineStyles({
            color: textPrimary,
          })}
        >
          {$t('printers.amsBackup.modalTitle')}
        </h2>
        <button
          type="button"
          onclick={onClose}
          class="p-1 rounded-md transition-colors hover:bg-black/10"
          style={inlineStyles({
            color: textSecondary,
          })}
          aria-label={$t('common.close')}
        >
          <X class="w-5 h-5" />
        </button>
      </div>

      <div
        class="flex items-center justify-between px-5 py-3 border-b"
        style={inlineStyles({
          borderColor,
          backgroundColor: sectionBg,
        })}
      >
        <div class="min-w-0 mr-3">
          <div
            class="text-sm font-medium"
            style={inlineStyles({
              color: textPrimary,
            })}
          >
            {isUnknown
              ? $t('printers.amsBackup.stateUnknown')
              : isOn
                ? $t('printers.amsBackup.stateOn')
                : $t('printers.amsBackup.stateOff')}
          </div>
          <p
            class="text-xs mt-0.5"
            style={inlineStyles({
              color: textSecondary,
            })}
          >
            {$t('printers.amsBackup.modalHelp')}
          </p>
        </div>
        <Toggle ariaLabel={$t('printers.amsBackup.modalTitle')} checked={isOn} onChange={onToggle} disabled={!canToggle || isUnknown || pending} />
      </div>

      <div class="flex-1 overflow-y-auto px-5 py-6">
        {#if pairs.length === 0}<p
            class="text-sm text-center py-8"
            style={inlineStyles({
              color: textSecondary,
            })}
          >
            {$t('printers.amsBackup.modalNoPairs')}
          </p>{:else}<div class="grid grid-cols-1 sm:grid-cols-2 gap-6 justify-items-center">
            {#each pairs as g (g.key)}
              <BackupRing
                group={g}
                {trayCountByAms}
                innerBg={modalBg}
                {textPrimary}
                {textSecondary}
                showExtruderBadge={effectiveDualNozzle}
                extruderLabel={g.extruder === 0
                  ? $t('printers.amsBackup.extruderRightShort')
                  : $t('printers.amsBackup.extruderLeftShort')}
              />
            {/each}
          </div>{/if}
      </div>
    </div>
  </div>{/if}
