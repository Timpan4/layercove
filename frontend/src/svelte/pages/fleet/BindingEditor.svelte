<script lang="ts">
  import {
    api,
    type SlicerCatalogBinding,
    type SlicerCatalogBindingInput,
    type SlicerCatalogClassification,
  } from '../../../api/client';
  import { createMutation } from './queries.svelte';
  import Button from '../../Button.svelte';
  import {
    displayedSlicerReadiness,
    slicerReadinessReasons,
    slicerReadinessState,
  } from '../../../utils/slicerReadiness';
  import { selectClass, errorMessage } from './PrinterSlicerBindingsData';
  import { t } from '../../i18n';

  let {
    binding,
    compatibleProfiles,
    classificationsReady,
    classificationError,
    canUpdate,
    onSaved,
  }: {
    binding: SlicerCatalogBinding;
    compatibleProfiles: SlicerCatalogClassification[];
    classificationsReady: boolean;
    classificationError?: Error | null;
    canUpdate: boolean;
    onSaved: () => void;
  } = $props();
  const change = createMutation({
    mutationFn: async (data: Partial<SlicerCatalogBindingInput> | null) => {
      if (data === null) await api.disableSlicerCatalogBinding(binding.id);
      else await api.updateSlicerCatalogBinding(binding.id, data);
    },
    onSuccess: () => onSaved(),
  });
  const onUpdate = (data: Partial<SlicerCatalogBindingInput> | null) => {
    if (canUpdate && !change.isPending) change.mutate(data);
  };
  const displayedReadiness = $derived(
    displayedSlicerReadiness(binding.readiness.state, binding.readiness.reason_codes),
  );
  const readinessText = $derived(slicerReadinessState($t, displayedReadiness));
  const processProfiles = $derived(
    compatibleProfiles.filter((profile) => profile.profile_type === 'process'),
  );
  const filamentProfiles = $derived(
    compatibleProfiles.filter((profile) => profile.profile_type === 'filament'),
  );
  const missingProcessDefault = $derived(
    classificationsReady && binding.default_process_profile_id != null &&
      !processProfiles.some((profile) => profile.profile_id === binding.default_process_profile_id),
  );
  const missingFilamentDefault = $derived(
    classificationsReady && binding.default_filament_profile_id != null &&
      !filamentProfiles.some((profile) => profile.profile_id === binding.default_filament_profile_id),
  );
</script>

<div class="rounded border border-bambu-dark-tertiary p-3" data-testid={`binding-${binding.id}`}>
  <div class="flex flex-wrap items-center gap-2 text-sm">
    <strong class="text-white">{binding.profile_name}</strong>
    <span class="text-bambu-gray">
      {$t('printerSlicerBindings.bindingSummary', {
        nozzle: binding.expected_nozzle_diameter,
        tool: binding.tool_index,
      })}
    </span>
    <span class={displayedReadiness === 'ready' ? 'text-green-400' : 'text-amber-400'}>
      {readinessText}
    </span>
    {#each slicerReadinessReasons($t, binding.readiness.reason_codes).filter((reason) => reason !== readinessText) as reason (reason)}
      <span class="text-xs text-bambu-gray">{reason}</span>
    {/each}
    {#if canUpdate}<Button
        class="ml-auto"
        size="sm"
        variant="danger"
        disabled={change.isPending}
        onclick={() => onUpdate(null)}
      >
        {$t('printerSlicerBindings.disable')}
      </Button>{/if}
  </div>
  {#if classificationError}
    <p role="alert" class="mt-2 text-sm text-red-400">
      {errorMessage(classificationError, $t('printerSlicerBindings.requestFailed'))}
    </p>
  {/if}
  {#key change.isError}
  <div class="mt-3 flex flex-wrap gap-3">
    <label class="text-sm text-bambu-gray">
      {$t('printerSlicerBindings.processDefault')}
      <select
        aria-label={$t('printerSlicerBindings.processDefaultFor', {
          name: binding.profile_name,
        })}
        class={`${selectClass} ml-2`}
        value={binding.default_process_profile_id ?? ''}
        disabled={!canUpdate || change.isPending || !classificationsReady}
        onchange={(event) =>
          onUpdate({
            default_process_profile_id: event.currentTarget.value ? Number(event.currentTarget.value) : null,
          })}
      >
        <option value="">{$t('printerSlicerBindings.noDefault')}</option>
        {#if missingProcessDefault}<option value={binding.default_process_profile_id ?? ''}>
            {$t('printerSlicerBindings.unavailableDefault', {
              id: binding.default_process_profile_id,
            })}
          </option>{/if}
        {#each processProfiles as profile (profile.profile_id)}
          <option value={profile.profile_id}>{profile.display_name}</option>
        {/each}
      </select>
    </label>
    <label class="text-sm text-bambu-gray">
      {$t('printerSlicerBindings.filamentDefault')}
      <select
        aria-label={$t('printerSlicerBindings.filamentDefaultFor', {
          name: binding.profile_name,
        })}
        class={`${selectClass} ml-2`}
        value={binding.default_filament_profile_id ?? ''}
        disabled={!canUpdate || change.isPending || !classificationsReady}
        onchange={(event) =>
          onUpdate({
            default_filament_profile_id: event.currentTarget.value ? Number(event.currentTarget.value) : null,
          })}
      >
        <option value="">{$t('printerSlicerBindings.noDefault')}</option>
        {#if missingFilamentDefault}<option value={binding.default_filament_profile_id ?? ''}>
            {$t('printerSlicerBindings.unavailableDefault', {
              id: binding.default_filament_profile_id,
            })}
          </option>{/if}
        {#each filamentProfiles as profile (profile.profile_id)}
          <option value={profile.profile_id}>{profile.display_name}</option>
        {/each}
      </select>
    </label>
    <label class="text-sm text-bambu-gray">
      {$t('printerSlicerBindings.rollout')}
      <select
        aria-label={$t('printerSlicerBindings.rolloutFor', {
          name: binding.profile_name,
        })}
        class={`${selectClass} ml-2`}
        value={binding.enforcement_state}
        disabled={!canUpdate || change.isPending}
        onchange={(event) =>
          onUpdate({
            enforcement_state: event.currentTarget.value as 'shadow' | 'enforced',
          })}
      >
        <option value="shadow">{$t('printerSlicerBindings.rolloutShadow')}</option>
        <option value="enforced">{$t('printerSlicerBindings.rolloutEnforced')}</option>
      </select>
    </label>
  </div>
  {/key}
  {#if change.error != null}<p role="alert" class="mt-2 text-sm text-red-400">
      {errorMessage(change.error, $t('printerSlicerBindings.requestFailed'))}
    </p>{/if}
</div>
