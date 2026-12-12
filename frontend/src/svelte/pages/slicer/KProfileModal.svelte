<script lang="ts">
  import { Gauge, Loader2, X, Trash2 } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import { type KProfileCreate, type KProfileDelete } from '../../../api/client';
  import { t } from '../../i18n';
  import { showToast } from '../../toast.svelte';
  import { untrack, onDestroy } from 'svelte';
  import { createMutation } from '../inventory/query.svelte';
  import { truncateK, getNozzleTypePrefix, extractFilamentName, type KProfileModalProps } from './kProfiles';
  import Button from '../../Button.svelte';
  import Card from './Card.svelte';
  import CardContent from './CardContent.svelte';
  let {
    profile,
    printerId,
    nozzleDiameter,
    existingProfiles = [],
    builtinFilaments = [],
    isDualNozzle = false,
    initialNote = '',
    initialNoteKey = null,
    onClose,
    onSave,
    onSaveNote,
    hasPermission,
  }: KProfileModalProps = $props();
  const formId = $props.id();
  let name = $state(untrack(() => profile?.name || ''));
  let kValue = $state(untrack(() => (profile?.k_value ? truncateK(profile.k_value) : '0.020')));
  let filamentId = $state(untrack(() => profile?.filament_id || ''));
  // Split nozzle into type and diameter
  let nozzleType = $state(
    untrack(() => (profile?.nozzle_id ? getNozzleTypePrefix(profile.nozzle_id) : 'HH00')),
  );
  let modalDiameter = $state(untrack(() => profile?.nozzle_diameter || nozzleDiameter));
  // For new profiles on dual-nozzle: allow selecting multiple extruders
  // For editing: use single extruder from the profile
  let selectedExtruders = $state<number[]>(
    untrack(() => (profile ? [profile.extruder_id] : isDualNozzle ? [0, 1] : [0])),
  );
  let isSyncing = $state(false);
  let savingProgress = $state({ current: 0, total: 0 });
  let syncTimeout: ReturnType<typeof setTimeout> | undefined;
  let disposed = false;
  onDestroy(() => {
    disposed = true;
    clearTimeout(syncTimeout);
  });

  // Printer changes become visible after the command is processed. Keep the dialog in its syncing state until then.
  function waitForSync(callback: () => void, delay: number) {
    if (disposed) return;
    isSyncing = true;
    syncTimeout = setTimeout(() => {
      isSyncing = false;
      callback();
    }, delay);
  }
  let note = $state(untrack(() => initialNote));
  // Extract unique filaments from existing K-profiles on the printer
  // Use builtin filament table for accurate name resolution (filament_id → name)
  // Falls back to extracting from profile name for custom/unknown presets
  const knownFilaments = $derived.by(() => {
    // Build lookup map from builtin filament names (includes cloud presets from parent)
    const builtinMap = new Map<string, string>();
    for (const bf of builtinFilaments) {
      builtinMap.set(bf.filament_id, bf.name);
    }

    const filamentMap = new Map<string, { id: string; name: string }>();
    for (const p of existingProfiles) {
      if (p.filament_id && !filamentMap.has(p.filament_id)) {
        // Prefer builtin name (accurate), fall back to extracting from profile name
        const builtinName = builtinMap.get(p.filament_id);
        const filamentName = builtinName || extractFilamentName(p.name || '');
        filamentMap.set(p.filament_id, {
          id: p.filament_id,
          name: filamentName || p.filament_id,
        });
      }
    }
    return Array.from(filamentMap.values()).sort((a, b) => a.name.localeCompare(b.name));
  });
  const saveMutation = createMutation({
    mutationFn: (data: KProfileCreate) => {
      return api.setKProfile(printerId, data);
    },
    onSuccess: () => {
      showToast($t('kProfiles.toast.profileSaved'));
      // Save note if it changed (including clearing it)
      if (onSaveNote && note !== initialNote) {
        let profileKey: string;
        if (note === '' && initialNoteKey) {
          // Clearing note: use the same key it was stored under
          profileKey = initialNoteKey;
        } else if (profile && profile.slot_id > 0) {
          // Editing: use setting_id if available, or composite key with slot_id
          profileKey =
            profile.setting_id || `slot_${profile.slot_id}_${profile.filament_id}_${profile.extruder_id}`;
        } else {
          // New profile: use name as key (will be matched when profile is loaded)
          profileKey = `name_${name}_${filamentId}`;
        }
        onSaveNote(profileKey, note);
      }
      waitForSync(onSave, 2500);
    },
    onError: (error: Error) => {
      console.error('[KProfile] Save error:', error);
      showToast(error.message, 'error');
      isSyncing = false;
    },
  });
  const deleteMutation = createMutation({
    mutationFn: (data: KProfileDelete) => {
      return api.deleteKProfile(printerId, data);
    },
    onSuccess: () => {
      showToast($t('kProfiles.toast.profileDeleted'));
      waitForSync(onClose, 4000);
    },
    onError: (error: Error) => {
      console.error('[KProfile] Delete error:', error);
      showToast(error.message, 'error');
      isSyncing = false;
    },
  });
  let showDeleteConfirm = $state(false);
  const handleDelete = () => {
    if (!profile) return;
    deleteMutation.mutate({
      slot_id: profile.slot_id,
      extruder_id: profile.extruder_id,
      nozzle_id: profile.nozzle_id,
      nozzle_diameter: profile.nozzle_diameter,
      filament_id: profile.filament_id,
      setting_id: profile.setting_id,
    });
  };
  const handleSubmit = async (e: SubmitEvent) => {
    e.preventDefault();

    // Validate at least one extruder is selected for dual-nozzle
    if (isDualNozzle && !profile && selectedExtruders.length === 0) {
      showToast($t('kProfiles.toast.selectAtLeastOneExtruder'), 'error');
      return;
    }

    // Format k_value to 6 decimal places for Bambu protocol
    const formattedKValue = parseFloat(kValue).toFixed(6);
    // Combine nozzle type and diameter into nozzle_id (e.g., "HH00-0.4")
    const nozzleId = `${nozzleType}-${modalDiameter}`;

    // For editing or single extruder: just save one profile
    if (profile || selectedExtruders.length === 1) {
      const payload = {
        name: name,
        k_value: formattedKValue,
        filament_id: filamentId,
        nozzle_id: nozzleId,
        nozzle_diameter: modalDiameter,
        extruder_id: profile ? profile.extruder_id : selectedExtruders[0],
        setting_id: profile?.setting_id,
        slot_id: profile?.slot_id ?? 0,
      };
      saveMutation.mutate(payload);
      return;
    }

    // For new profiles with multiple extruders: use batch endpoint
    isSyncing = true;
    savingProgress = { current: 1, total: selectedExtruders.length };

    // Build payload for all selected extruders
    const batchPayload = selectedExtruders.map((extruderId) => ({
      name: name,
      k_value: formattedKValue,
      filament_id: filamentId,
      nozzle_id: nozzleId,
      nozzle_diameter: modalDiameter,
      extruder_id: extruderId,
      setting_id: undefined,
      slot_id: 0,
    }));

    try {
      await api.setKProfilesBatch(printerId, batchPayload);
      showToast($t('kProfiles.toast.profilesSaved', { count: selectedExtruders.length }));
      // Save note for new batch profiles
      if (onSaveNote && note) {
        const profileKey = `name_${name}_${filamentId}`;
        onSaveNote(profileKey, note);
      }
    } catch (error) {
      console.error('[KProfile] Failed to save batch:', error);
      showToast($t('kProfiles.toast.failedToSaveBatch'), 'error');
      isSyncing = false;
      savingProgress = { current: 0, total: 0 };
      return;
    }

    savingProgress = { current: selectedExtruders.length, total: selectedExtruders.length };
    waitForSync(onSave, 3000);
  };
</script>

<div class="fixed inset-0 bg-black/50 flex items-center justify-center z-50 p-4">
  <Card className="w-full max-w-md relative">
    {#if isSyncing}
      <div
        class="absolute inset-0 bg-bambu-dark-secondary/90 flex flex-col items-center justify-center z-10 rounded-lg"
      >
        <Loader2 class="w-8 h-8 text-bambu-green animate-spin mb-3" />
        <p class="text-white font-medium">
          {savingProgress.total > 1
            ? $t('kProfiles.modal.savingExtruder', {
                current: savingProgress.current,
                total: savingProgress.total,
              })
            : $t('kProfiles.modal.syncing')}
        </p>
        <p class="text-bambu-gray text-sm mt-1">{$t('kProfiles.modal.pleaseWait')}</p>
      </div>
    {/if}
    <CardContent className="p-0">
      <div class="flex items-center justify-between p-4 border-b border-bambu-dark-tertiary">
        <h2 class="text-xl font-semibold text-white">
          {profile ? $t('kProfiles.modal.editTitle') : $t('kProfiles.modal.addTitle')}
        </h2>
        <button
          onclick={onClose}
          class="text-bambu-gray hover:text-white transition-colors"
          disabled={isSyncing}
        >
          <X class="w-5 h-5" />
        </button>
      </div>
      <form onsubmit={handleSubmit} class="p-4 space-y-4">
        <div>
          <label for={`${formId}-name`} class="block text-sm text-bambu-gray mb-1">
            {$t('kProfiles.modal.profileName')}
          </label>
          <input
            id={`${formId}-name`}
            type="text"
            value={name}
            oninput={(e) => (name = e.currentTarget.value)}
            disabled={!!profile}
            class={`w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none ${profile ? 'opacity-60 cursor-not-allowed' : ''}`}
            placeholder={$t('kProfiles.modal.profileNamePlaceholder')}
            required={!profile}
          />
        </div>
        <div>
          <label for={`${formId}-k-value`} class="block text-sm text-bambu-gray mb-1">
            {$t('kProfiles.modal.kValue')}
          </label>
          <input
            id={`${formId}-k-value`}
            type="text"
            inputmode="decimal"
            value={kValue}
            oninput={(e) => {
              // Allow typing any decimal value
              const val = e.currentTarget.value;
              if (val === '' || /^\d*\.?\d*$/.test(val)) {
                kValue = val;
              }
            }}
            onblur={(e) => {
              // Format to 3 decimal places on blur
              const num = parseFloat(e.currentTarget.value);
              if (!isNaN(num)) {
                kValue = (Math.trunc(num * 1000) / 1000).toFixed(3);
              }
            }}
            class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none font-mono"
            placeholder={$t('kProfiles.modal.kValuePlaceholder')}
            required
          />
          <p class="text-xs text-bambu-gray mt-1">{$t('kProfiles.modal.kValueHelp')}</p>
        </div>
        <div>
          <label for={`${formId}-filament`} class="block text-sm text-bambu-gray mb-1">
            {$t('kProfiles.modal.filament')}
          </label>
          <select
            id={`${formId}-filament`}
            value={filamentId}
            onchange={(e) => {
              const newFilamentId = e.currentTarget.value;
              filamentId = newFilamentId;
              // Auto-generate profile name when filament is selected (for new profiles)
              // Only auto-generate if name is empty - don't overwrite user input
              if (!profile && newFilamentId && !name) {
                const selectedFilament = knownFilaments.find((f) => f.id === newFilamentId);
                if (selectedFilament) {
                  const flowLabel = nozzleType === 'HH00' ? 'HF' : 'S';
                  name = `${flowLabel} ${selectedFilament.name}`;
                }
              }
            }}
            disabled={!!profile}
            class={`w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none ${profile ? 'opacity-60 cursor-not-allowed' : ''}`}
            required={!profile}
          >
            <option value="">{$t('kProfiles.modal.selectFilament')}</option>
            {#if profile?.filament_id}
              <option value={profile.filament_id}>
                {knownFilaments.find((f) => f.id === profile.filament_id)?.name || profile.filament_id}
              </option>
            {/if}
            {#if !profile}{#each knownFilaments as f (f.id)}
                <option value={f.id}> {f.name} </option>
              {/each}
            {/if}
          </select>
          {#if !profile && knownFilaments.length === 0}
            <p class="text-xs text-bambu-gray mt-1">{$t('kProfiles.modal.noFilamentsHelp')}</p>
          {/if}
        </div>
        <div class="grid grid-cols-2 gap-4">
          <div>
            <label for={`${formId}-flow-type`} class="block text-sm text-bambu-gray mb-1">
              {$t('kProfiles.modal.flowType')}
            </label>
            <select
              id={`${formId}-flow-type`}
              value={nozzleType}
              onchange={(e) => {
                const newNozzleType = e.currentTarget.value;
                nozzleType = newNozzleType;
                // Update profile name when flow type changes (for new profiles)
                // Only auto-generate if name is empty - don't overwrite user input
                if (!profile && filamentId && !name) {
                  const selectedFilament = knownFilaments.find((f) => f.id === filamentId);
                  if (selectedFilament) {
                    const flowLabel = newNozzleType === 'HS00' ? 'HF' : 'S';
                    name = `${flowLabel} ${selectedFilament.name}`;
                  }
                }
              }}
              disabled={!!profile}
              class={`w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none ${profile ? 'opacity-60 cursor-not-allowed' : ''}`}
            >
              <option value="HH00">{$t('kProfiles.modal.highFlow')}</option>
              <option value="HS00">{$t('kProfiles.modal.standard')}</option>
            </select>
          </div>
          <div>
            <label for={`${formId}-nozzle-size`} class="block text-sm text-bambu-gray mb-1">
              {$t('kProfiles.modal.nozzleSize')}
            </label>
            <select
              id={`${formId}-nozzle-size`}
              value={modalDiameter}
              onchange={(e) => (modalDiameter = e.currentTarget.value)}
              disabled={!!profile}
              class={`w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none ${profile ? 'opacity-60 cursor-not-allowed' : ''}`}
            >
              <option value="0.2">0.2mm</option> <option value="0.4">0.4mm</option>
              <option value="0.6">0.6mm</option> <option value="0.8">0.8mm</option>
            </select>
          </div>
        </div>
        {#if isDualNozzle}
          <div>
            <p class="block text-sm text-bambu-gray mb-1">
              {profile ? $t('kProfiles.modal.extruder') : $t('kProfiles.modal.extruders')}
            </p>
            {#if profile}
              <div
                class="px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white opacity-60"
              >
                {profile.extruder_id === 1 ? $t('kProfiles.modal.left') : $t('kProfiles.modal.right')}
              </div>
            {:else}
              <div class="flex gap-4">
                <label class="flex items-center gap-2 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={selectedExtruders.includes(1)}
                    onchange={(e) => {
                      if (e.currentTarget.checked) {
                        selectedExtruders = [...selectedExtruders, 1];
                      } else {
                        selectedExtruders = selectedExtruders.filter((id) => id !== 1);
                      }
                    }}
                    class="w-4 h-4 rounded border-bambu-dark-tertiary bg-bambu-dark text-bambu-green focus:ring-bambu-green focus:ring-offset-0 accent-bambu-green"
                  /> <span class="text-white">{$t('kProfiles.modal.left')}</span>
                </label>
                <label class="flex items-center gap-2 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={selectedExtruders.includes(0)}
                    onchange={(e) => {
                      if (e.currentTarget.checked) {
                        selectedExtruders = [...selectedExtruders, 0];
                      } else {
                        selectedExtruders = selectedExtruders.filter((id) => id !== 0);
                      }
                    }}
                    class="w-4 h-4 rounded border-bambu-dark-tertiary bg-bambu-dark text-bambu-green focus:ring-bambu-green focus:ring-offset-0 accent-bambu-green"
                  /> <span class="text-white">{$t('kProfiles.modal.right')}</span>
                </label>
              </div>
            {/if}
          </div>
        {/if}
        <div>
          <label for={`${formId}-notes`} class="block text-sm text-bambu-gray mb-1">
            {$t('kProfiles.modal.notes')}
          </label>
          <textarea
            id={`${formId}-notes`}
            value={note}
            oninput={(e) => (note = e.currentTarget.value)}
            placeholder={$t('kProfiles.modal.notesPlaceholder')}
            rows={2}
            class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:border-bambu-green focus:outline-none resize-none"
          ></textarea>
          <p class="text-xs text-bambu-gray mt-1">{$t('kProfiles.modal.notesHelp')}</p>
        </div>
        <div class="flex gap-2 pt-4">
          {#if profile}
            <Button
              type="button"
              variant="secondary"
              onclick={() => (showDeleteConfirm = true)}
              disabled={deleteMutation.isPending || isSyncing || !hasPermission('kprofiles:delete')}
              title={!hasPermission('kprofiles:delete') ? $t('kProfiles.permission.noDelete') : undefined}
              class="text-red-500 hover:bg-red-500/10"
            >
              {#if deleteMutation.isPending}
                <Loader2 class="w-4 h-4 animate-spin" />
              {:else}
                <Trash2 class="w-4 h-4" />
              {/if}
            </Button>
          {/if}
          <Button type="button" variant="secondary" onclick={onClose} disabled={isSyncing} class="flex-1">
            {$t('common.cancel')}
          </Button>
          <Button
            type="submit"
            disabled={saveMutation.isPending ||
              isSyncing ||
              !hasPermission(profile ? 'kprofiles:update' : 'kprofiles:create')}
            title={!hasPermission(profile ? 'kprofiles:update' : 'kprofiles:create')
              ? $t(profile ? 'kProfiles.permission.noUpdate' : 'kProfiles.permission.noCreate')
              : undefined}
            class="flex-1"
          >
            {#if saveMutation.isPending}
              <Loader2 class="w-4 h-4 animate-spin" />
            {:else}
              <Gauge class="w-4 h-4" />
            {/if}
            {$t('common.save')}
          </Button>
        </div>
      </form>
    </CardContent>
  </Card>
  {#if showDeleteConfirm}
    <div class="fixed inset-0 bg-black/70 flex items-center justify-center z-[60]">
      <Card className="w-full max-w-sm">
        <CardContent className="p-6">
          <div class="flex items-center gap-3 mb-4">
            <div class="w-10 h-10 rounded-full bg-red-500/20 flex items-center justify-center">
              <Trash2 class="w-5 h-5 text-red-500" />
            </div>
            <div>
              <h3 class="text-lg font-semibold text-white">{$t('kProfiles.deleteConfirm.title')}</h3>
              <p class="text-sm text-bambu-gray">{$t('kProfiles.deleteConfirm.cannotUndo')}</p>
            </div>
          </div>
          <p class="text-bambu-gray mb-6">{$t('kProfiles.deleteConfirm.message', { name: profile?.name })}</p>
          <div class="flex gap-3">
            <Button variant="secondary" onclick={() => (showDeleteConfirm = false)} class="flex-1">
              {$t('common.cancel')}
            </Button>
            <Button
              onclick={() => {
                showDeleteConfirm = false;
                handleDelete();
              }}
              disabled={deleteMutation.isPending}
              class="flex-1 bg-red-500 hover:bg-red-600 text-white"
            >
              {#if deleteMutation.isPending}
                <Loader2 class="w-4 h-4 animate-spin" />
              {:else}
                <Trash2 class="w-4 h-4" />
              {/if}
              {$t('common.delete')}
            </Button>
          </div>
        </CardContent>
      </Card>
    </div>
  {/if}
</div>
