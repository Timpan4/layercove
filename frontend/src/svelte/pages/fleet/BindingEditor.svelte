<script lang="ts">
  import {
    type SlicerCatalogBinding,
    type SlicerCatalogBindingInput,
    type SlicerCatalogClassification,
  } from '../../../api/client';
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
    classificationsLoading,
    canUpdate,
    updatePending,
    updateError,
    disablePending,
    onUpdate,
    onDisable,
  }: {
    binding: SlicerCatalogBinding;
    compatibleProfiles: SlicerCatalogClassification[];
    classificationsLoading: boolean;
    canUpdate: boolean;
    updatePending: boolean;
    updateError: unknown;
    disablePending: boolean;
    onUpdate: (data: Partial<SlicerCatalogBindingInput>) => void;
    onDisable: () => void;
  } = $props();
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
    binding.default_process_profile_id != null &&
      !processProfiles.some((profile) => profile.profile_id === binding.default_process_profile_id),
  );
  const missingFilamentDefault = $derived(
    binding.default_filament_profile_id != null &&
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
        disabled={disablePending}
        onclick={onDisable}
      >
        {$t('printerSlicerBindings.disable')}
      </Button>{/if}
  </div>
  <div class="mt-3 flex flex-wrap gap-3">
    <label class="text-sm text-bambu-gray">
      {$t('printerSlicerBindings.processDefault')}
      <select
        aria-label={$t('printerSlicerBindings.processDefaultFor', {
          name: binding.profile_name,
        })}
        class={`${selectClass} ml-2`}
        value={binding.default_process_profile_id ?? ''}
        disabled={!canUpdate || updatePending || classificationsLoading}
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
        disabled={!canUpdate || updatePending || classificationsLoading}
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
        disabled={!canUpdate || updatePending}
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
  {#if updateError != null}<p role="alert" class="mt-2 text-sm text-red-400">
      {errorMessage(updateError, $t('printerSlicerBindings.requestFailed'))}
    </p>{/if}
</div>
