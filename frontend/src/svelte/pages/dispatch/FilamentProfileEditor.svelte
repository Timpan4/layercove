<script lang="ts">
  import { untrack } from 'svelte';
  import { api, type SlicerCatalogProfile } from '../../../api/client';
  import { auth, hasPermission } from '../../auth.svelte';
  import { resource } from './resource.svelte';
  import { modal } from './modal';

  const readOnly = new Set(['name', 'type', 'from', 'inherits', 'setting_id', 'filament_id', 'filament_settings_id',
    'version', 'instantiation', 'is_custom_defined', 'nozzle_diameter']);
  const fields = [
    ['nozzle_temperature', 'Nozzle temperature (°C)'],
    ['nozzle_temperature_initial_layer', 'First-layer nozzle temperature (°C)'],
    ['hot_plate_temp', 'Smooth PEI bed temperature (°C)'],
    ['textured_plate_temp', 'Textured PEI bed temperature (°C)'],
    ['filament_flow_ratio', 'Flow ratio'],
    ['filament_max_volumetric_speed', 'Max volumetric speed (mm³/s)'],
    ['pressure_advance', 'Pressure advance'],
  ] as const;
  const inputClass = 'w-full rounded border border-white/20 bg-bambu-dark p-2 text-sm text-white';

  function editableFilamentSettings(content: Record<string, unknown>) {
    return Object.fromEntries(Object.entries(content).filter(([key]) =>
      /^[a-z][a-z0-9_]*$/.test(key) && !readOnly.has(key) && !key.startsWith('compatible_')));
  }

  let { profile, onSaved, onClose }: {
    profile: SlicerCatalogProfile;
    onSaved: (profileId: number) => Promise<void>;
    onClose: () => void;
  } = $props();

  let name = $state(untrack(() => `${profile.display_name} - edited`));
  let text = $state<string | null>(null);
  let share = $state(false);
  let saving = $state(false);
  let error = $state('');
  let savedId = $state<number | null>(null);
  const revision = resource(() => profile.revision_id, id => api.getSlicerCatalogRevision(id));
  const original = $derived(revision.data ? editableFilamentSettings(revision.data.content) : {});
  const currentText = $derived(text ?? JSON.stringify(original, null, 2));
  const parsed = $derived.by(() => {
    try {
      const result: unknown = JSON.parse(currentText);
      return result && typeof result === 'object' && !Array.isArray(result)
        ? Object.fromEntries(Object.entries(result)) : null;
    } catch { return null; }
  });
  const locked = $derived(saving || savedId !== null);
  const changeField = (key: string, value: string) => {
    if (!parsed) return;
    const prior = parsed[key];
    // A one-tool field may be an Orca array. Keep that shape and every other slot.
    const scalar = Array.isArray(prior) ? prior[0] : prior;
    const next = typeof scalar === 'number' && value.trim() && Number.isFinite(Number(value)) ? Number(value) : value;
    text = JSON.stringify({ ...parsed, [key]: Array.isArray(prior) ? [next, ...prior.slice(1)] : next }, null, 2);
  };
  const save = async () => {
    if (!parsed || !revision.data || saving || !hasPermission('settings:update')) return;
    saving = true;
    error = '';
    try {
      let profileId = savedId;
      if (profileId === null) {
        const overrides = Object.fromEntries(Object.entries(parsed).filter(([key, value]) =>
          JSON.stringify(value) !== JSON.stringify(original[key])));
        // Removing a setting is ambiguous for inherited presets; require a value.
        if (Object.keys(original).some((key) => !Object.hasOwn(parsed, key))) throw new Error('Keep existing setting keys; change their values instead of deleting them.');
        const saved = await api.copySlicerFilament(profile.profile_id, {
          base_revision_id: revision.data.id, name, overrides, share_local_copy: share,
        });
        profileId = saved.profile_id;
        savedId = profileId;
      }
      await onSaved(profileId);
      onClose();
    } catch (err) {
      error = err instanceof Error ? err.message : 'Could not save the filament profile.';
    } finally { saving = false; }
  };

</script>

<dialog use:modal aria-labelledby="filament-editor-title"
  oncancel={(event) => { event.preventDefault(); if (!saving) onClose(); }}
  class="m-auto max-h-[90vh] w-[min(42rem,95vw)] overflow-y-auto rounded-lg border border-white/20 bg-bambu-dark-secondary p-5 text-white backdrop:bg-black/60">
  <div class="flex items-center justify-between gap-4">
    <h2 id="filament-editor-title" class="text-lg font-semibold">Edit filament profile</h2>
    <button type="button" onclick={onClose} disabled={saving} aria-label="Close filament editor">Close</button>
  </div>
  <p class="my-3 text-sm text-bambu-gray-light">Save an active local copy.{auth.authEnabled ? ' Without sharing, only you can use it.' : ''} The original profile and existing jobs stay unchanged. Compatibility declarations are preserved.</p>
  {#if revision.loading}
    <p>Loading profile…</p>
  {:else if revision.error}
    <p role="alert">Could not load the selected profile revision. {revision.error.message}</p>
  {:else if revision.data}
    <div class="space-y-4">
      <label class="block text-sm">Copy name<input class={inputClass} bind:value={name} maxlength={300} disabled={locked} /></label>
      {#each fields as [key, label]}
        {@const value = parsed?.[key]}
        <label class="block text-sm">{label}<input class={inputClass} inputmode="decimal"
          value={String((Array.isArray(value) ? value[0] : value) ?? '')} disabled={locked || !parsed}
          placeholder="Inherited / unset" oninput={event => changeField(key, event.currentTarget.value)} /></label>
      {/each}
      <details>
        <summary class="cursor-pointer text-sm">All filament settings (JSON)</summary>
        <textarea aria-label="Filament settings JSON" class="{inputClass} mt-2 h-72 font-mono text-xs" value={currentText}
          spellcheck={false} disabled={locked} oninput={event => text = event.currentTarget.value}></textarea>
        {#if !parsed}<p role="alert">Enter a JSON object with filament setting values.</p>{/if}
      </details>
      {#if auth.authEnabled}
        <label class="flex items-start gap-2 text-sm"><input type="checkbox" bind:checked={share} disabled={locked} />
          Share this copy with everyone on this installation.</label>
      {/if}
      {#if !hasPermission('settings:update')}<p role="alert">Saving profiles requires settings:update permission.</p>{/if}
      {#if error}<p role="alert" class="text-red-300">{savedId !== null ? 'The copy was saved. ' : ''}{error}</p>{/if}
      <button type="button" onclick={save} disabled={saving || !parsed || !name.trim() || !hasPermission('settings:update')}
        class="rounded bg-bambu-green px-4 py-2 text-sm text-black disabled:opacity-40">{saving ? 'Saving…' : savedId !== null ? 'Use saved copy' : 'Save and use local copy'}</button>
    </div>
  {/if}
</dialog>
