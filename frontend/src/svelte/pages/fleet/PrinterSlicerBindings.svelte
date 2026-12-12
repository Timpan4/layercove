<script lang="ts">
  import { api, type Printer, type SlicerCatalogBindingInput } from '../../../api/client';
  import { queryKeys } from '../../../api/queryKeys';
  import Button from '../../Button.svelte';
  import Card from './Card.svelte';
  import CardContent from './CardContent.svelte';
  import ConfirmModal from './ConfirmModal.svelte';
  import {
    selectClass,
    inputClass,
    DEFAULT_NOZZLE_MM,
    errorMessage,
    isP1S,
    profileMatchesModel,
    reportedNozzle,
    standardPresetFor,
    RejectedStandardRevisionError,
    importStandardPreset,
  } from './PrinterSlicerBindingsData';
  import BindingEditor from './BindingEditor.svelte';
  import { createQuery, createQueries, createMutation, queryClient } from './queries.svelte';
  import { t } from '../../i18n';
  import { url } from '../../router';
  import { auth, hasPermission } from '../../auth.svelte';
  import { untrack } from 'svelte';
  import ProfileLink from './ProfileLink.svelte';

  let {
    printers,
  }: {
    printers: Printer[];
  } = $props();
  const location = $derived($url);
  const authEnabled = $derived(auth.authEnabled);
  const canUpdate = $derived(!authEnabled || hasPermission('printers:update'));
  const canImportStandard = $derived(canUpdate && (!authEnabled || hasPermission('settings:update')));
  const activePrinters = $derived(printers.filter((printer) => printer.is_active));
  $effect(() => {
    void [printers, location.hash];
    return untrack(() => {
      const target = printers.find(
        (printer) => printer.is_active && location.hash === `#slicer-binding-${printer.id}`,
      );
      if (target) document.getElementById(`slicer-binding-${target.id}`)?.scrollIntoView?.();
    });
  });
  let draft = $state.raw<SlicerCatalogBindingInput | null>(null);
  let suggestedDraft = $state.raw<SlicerCatalogBindingInput | null>(null);
  let advancedOpen = $state.raw(false);
  let importCandidate = $state.raw<{
    printerId: number;
    presetName: string;
  } | null>(null);
  const profilesQuery = createQuery(() => ({
    queryKey: ['slicerCatalogProfiles'],
    queryFn: () => api.listSlicerCatalogProfiles(),
  }));
  const profiles = $derived(profilesQuery.current);
  const bindingQueriesQuery = createQueries(() =>
    activePrinters.map((printer) => ({
      queryKey: ['slicerCatalogBindings', printer.id],
      queryFn: () => api.listSlicerCatalogBindings(printer.id),
    })),
  );
  const bindingQueries = $derived(bindingQueriesQuery.current);
  const statusQueriesQuery = createQueries(() =>
    activePrinters.map((printer) => ({
      queryKey: queryKeys.printerStatus(printer.id),
      queryFn: () => api.getPrinterStatus(printer.id),
      staleTime: 30 * 1000,
    })),
  );
  const statusQueries = $derived(statusQueriesQuery.current);
  const p1sPrinters = $derived(activePrinters.filter(isP1S));
  const suggestionQueriesQuery = createQueries(() =>
    p1sPrinters.map((printer) => ({
      queryKey: ['slicerCatalogSuggestion', printer.id],
      queryFn: () => api.getSlicerCatalogBindingSuggestion(printer.id),
    })),
  );
  const suggestionQueries = $derived(suggestionQueriesQuery.current);
  const activeBindings = $derived(
    bindingQueries.flatMap((query) => (query.data ?? []).filter((binding) => binding.is_active)),
  );
  const classificationQueriesQuery = createQueries(() =>
    activeBindings.map((binding) => ({
      queryKey: ['slicerCatalogGroups', binding.printer_id, binding.id],
      queryFn: () => api.getSlicerCatalogGroups(binding.printer_id, binding.id),
    })),
  );
  const classificationQueries = $derived(classificationQueriesQuery.current);
  const classifications = $derived(
    new Map(activeBindings.map((binding, index) => [binding.id, classificationQueries[index]])),
  );
  const refreshPrinter = (printerId: number) => {
    queryClient.invalidateQueries({
      queryKey: ['slicerCatalogBindings'],
    });
    queryClient.invalidateQueries({
      queryKey: ['slicerCatalogSuggestion', printerId],
    });
    queryClient.invalidateQueries({
      queryKey: ['slicerCatalogGroups'],
    });
  };
  const create = createMutation({
    mutationFn: api.createSlicerCatalogBinding,
    onSuccess: (binding) => {
      draft = null;
      refreshPrinter(binding.printer_id);
    },
  });
  const update = createMutation({
    mutationFn: ({ bindingId, data }: { bindingId: number; data: Partial<SlicerCatalogBindingInput> }) =>
      api.updateSlicerCatalogBinding(bindingId, data),
    onSuccess: (binding) => refreshPrinter(binding.printer_id),
  });
  const disable = createMutation({
    mutationFn: ({ bindingId }: { bindingId: number; printerId: number }) =>
      api.disableSlicerCatalogBinding(bindingId),
    onSuccess: (_, variables) => refreshPrinter(variables.printerId),
  });
  const importStandard = createMutation({
    mutationFn: ({ presetName }: { printerId: number; presetName: string }) =>
      importStandardPreset(presetName),
    onSettled: () => {
      queryClient.invalidateQueries({
        queryKey: ['slicerCatalogProfiles'],
      });
      queryClient.invalidateQueries({
        queryKey: ['slicerCatalogSuggestion'],
      });
      queryClient.invalidateQueries({
        queryKey: ['slicerCatalogBindings'],
      });
    },
  });
  const printerProfiles = $derived(
    (profiles.data ?? []).filter((profile) => profile.profile_type === 'printer' && !profile.tombstoned),
  );
  const nozzleFor = (printerId: number) => {
    const index = activePrinters.findIndex((printer) => printer.id === printerId);
    return reportedNozzle(statusQueries[index]?.data) ?? DEFAULT_NOZZLE_MM;
  };
  const startDraft = (printerId: number, profileId = printerProfiles[0]?.profile_id ?? 0) => {
    advancedOpen = false;
    draft = {
      printer_id: printerId,
      profile_id: profileId,
      expected_nozzle_diameter: nozzleFor(printerId),
      tool_index: 0,
      enforcement_state: 'shadow',
    };
  };
  const suggestedProfileFor = (printer: Printer) => {
    const index = p1sPrinters.findIndex((item) => item.id === printer.id);
    const suggestion = index >= 0 ? suggestionQueries[index]?.data : undefined;
    return printerProfiles.find((profile) => profile.profile_id === suggestion?.suggested_profile_ids[0]);
  };
  const needsCatalogImport = (printer: Printer) => {
    const model = printer.model?.trim() ?? '';
    return (
      profiles.isSuccess &&
      printer.provider === 'bambu' &&
      model !== '' &&
      !suggestedProfileFor(printer) &&
      !printerProfiles.some((profile) => profileMatchesModel(profile, model))
    );
  };
  const standardPresetsNeeded = $derived(
    activePrinters.some(
      (printer, index) =>
        needsCatalogImport(printer) &&
        !(bindingQueries[index]?.data ?? []).some((binding) => binding.is_active),
    ),
  );
  const standardPresetsQuery = createQuery(() => ({
    queryKey: ['slicer-presets'],
    queryFn: () => api.getSlicerPresets(),
    enabled: standardPresetsNeeded && canImportStandard,
  }));
  const standardPresets = $derived(standardPresetsQuery.current);
</script>

{#if !!activePrinters.length}<Card>
    <CardContent>
      <div class="mb-4 flex flex-wrap items-center justify-between gap-2">
        <div>
          <h2 class="text-lg font-semibold text-white">{$t('printerSlicerBindings.title')}</h2>
          <p class="text-sm text-bambu-gray">{$t('printerSlicerBindings.subtitle')}</p>
        </div>
        {#if !canUpdate}<span class="text-sm text-amber-400">
            {$t('printerSlicerBindings.permissionRequired')}
          </span>{/if}
      </div>

      <div class="space-y-4">
        {#each activePrinters as printer, printerIndex (printer.id)}
          {@const query = bindingQueries[printerIndex]}
          {@const bindings = (query.data ?? []).filter((binding) => binding.is_active)}
          {@const suggestedProfile = suggestedProfileFor(printer)}
          {@const setupRequired = printer.provider === 'moonraker' && bindings.length === 0}
          {@const model = printer.model?.trim() ?? ''}
          {@const importNeeded = needsCatalogImport(printer)}
          {@const standardPreset =
            importNeeded && canImportStandard
              ? standardPresetFor(standardPresets.data?.standard.printer ?? [], model, nozzleFor(printer.id))
              : undefined}
          {@const pendingImport =
            importStandard.isPending && importStandard.variables?.printerId === printer.id
              ? importStandard.variables
              : null}
          {@const failedImport =
            importStandard.isError && importStandard.variables?.printerId === printer.id
              ? importStandard.variables
              : null}
          <section
            id={`slicer-binding-${printer.id}`}
            class="scroll-mt-4 rounded-lg border border-bambu-dark-tertiary p-3"
          >
            <div class="flex flex-wrap items-center gap-2">
              <h3 class="font-medium text-white">{printer.name}</h3>
              <span class="text-xs text-bambu-gray">
                {printer.provider} · {printer.model || $t('printerSlicerBindings.modelUnknown')}
              </span>
              {#if setupRequired}<span class="text-xs text-amber-400">
                  {$t('printerSlicerBindings.setupRequired')}
                </span>{/if}
              <div class="ml-auto flex gap-2">
                {#if canUpdate && !importNeeded}<Button
                    variant="secondary"
                    size="sm"
                    onclick={() => startDraft(printer.id)}
                    disabled={!printerProfiles.length}
                  >
                    {$t('printerSlicerBindings.chooseProfile')}
                  </Button>{/if}
              </div>
            </div>

            {#if query.error}<p role="alert" class="mt-2 text-sm text-red-400">
                {errorMessage(query.error, $t('printerSlicerBindings.requestFailed'))}
              </p>{/if}
            {#if !query.isLoading && !query.error && bindings.length === 0 && importNeeded}<div
                class="mt-2 space-y-2 text-sm text-bambu-gray"
              >
                {#if standardPresets.isLoading}<p role="status">
                    {$t('printerSlicerBindings.checkingStandard')}
                  </p>{/if}
                {#if !standardPresets.isLoading && standardPreset}
                  <Button
                    size="sm"
                    disabled={importStandard.isPending}
                    onclick={() =>
                      (importCandidate = {
                        printerId: printer.id,
                        presetName: standardPreset.name,
                      })}
                  >
                    {$t('printerSlicerBindings.addStandardPreset', {
                      preset: standardPreset.name,
                    })}
                  </Button>
                  <p>
                    <ProfileLink i18nKey="printerSlicerBindings.importFromProfiles" />
                  </p>
                {/if}
                {#if !standardPresets.isLoading && !standardPreset}<p>
                    <ProfileLink
                      i18nKey="printerSlicerBindings.importProfile"
                      values={{
                        model,
                      }}
                    />
                  </p>{/if}
                {#if pendingImport}<p role="status">
                    {$t('printerSlicerBindings.addingStandardPreset', {
                      preset: pendingImport.presetName,
                    })}
                  </p>{/if}
                {#if failedImport}<p role="alert">
                    {$t('printerSlicerBindings.importFailed', {
                      detail: errorMessage(importStandard.error, $t('printerSlicerBindings.requestFailed')),
                    })}
                    {#if !(importStandard.error instanceof RejectedStandardRevisionError)}<Button
                        class="ml-2"
                        size="sm"
                        variant="secondary"
                        onclick={() => importStandard.mutate(failedImport)}
                      >
                        {$t('common.retry')}
                      </Button>{/if}
                  </p>{/if}
              </div>{/if}
            {#if !query.isLoading && !query.error && bindings.length === 0 && !importNeeded}<p
                class="mt-2 text-sm text-bambu-gray"
              >
                {$t('printerSlicerBindings.notSetUp', {
                  printer: printer.name,
                })}
              </p>{/if}
            {#if suggestedProfile}<div class="mt-2 flex flex-wrap items-center gap-2 text-sm">
                <span class="text-bambu-gray">
                  {$t('printerSlicerBindings.suggestion', {
                    profile: suggestedProfile.display_name,
                    nozzle: nozzleFor(printer.id),
                  })}
                </span>
                {#if canUpdate}<Button
                    size="sm"
                    onclick={() =>
                      (suggestedDraft = {
                        printer_id: printer.id,
                        profile_id: suggestedProfile.profile_id,
                        expected_nozzle_diameter: nozzleFor(printer.id),
                        tool_index: 0,
                        enforcement_state: 'shadow',
                      })}
                  >
                    {$t('printerSlicerBindings.useSuggestion')}
                  </Button>{/if}
              </div>{/if}
            <div class="mt-3 space-y-3">
              {#each bindings as binding (binding.id)}
                <BindingEditor
                  {binding}
                  compatibleProfiles={classifications.get(binding.id)?.data?.selected_printer ?? []}
                  classificationsLoading={classifications.get(binding.id)?.isLoading ?? false}
                  {canUpdate}
                  updatePending={update.isPending && update.variables?.bindingId === binding.id}
                  updateError={update.variables?.bindingId === binding.id ? update.error : null}
                  disablePending={disable.isPending && disable.variables?.bindingId === binding.id}
                  onUpdate={(data) =>
                    update.mutate({
                      bindingId: binding.id,
                      data,
                    })}
                  onDisable={() =>
                    disable.mutate({
                      bindingId: binding.id,
                      printerId: printer.id,
                    })}
                />
              {/each}
            </div>
          </section>
        {/each}
      </div>

      {#if draft}<div
          role="dialog"
          aria-modal="true"
          class="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4"
        >
          <Card class="w-full max-w-lg">
            <CardContent>
              <h3 class="text-lg font-semibold text-white">{$t('printerSlicerBindings.createTitle')}</h3>
              <div class="mt-4 grid gap-3 sm:grid-cols-2">
                <label class="text-sm text-bambu-gray">
                  {$t('printerSlicerBindings.printerProfile')}
                  <select
                    aria-label={$t('printerSlicerBindings.printerProfile')}
                    class={`${selectClass} mt-1 w-full`}
                    value={draft.profile_id}
                    onchange={(event) =>
                      draft &&
                      (draft = {
                        ...draft,
                        profile_id: Number(event.currentTarget.value),
                      })}
                  >
                    {#each printerProfiles as profile (profile.profile_id)}
                      <option value={profile.profile_id}>{profile.display_name}</option>
                    {/each}
                  </select>
                </label>
                <label class="text-sm text-bambu-gray">
                  {$t('printerSlicerBindings.nozzle')}
                  <input
                    aria-label={$t('printerSlicerBindings.nozzle')}
                    class={`${inputClass} mt-1 block`}
                    type="number"
                    min="0.01"
                    step="0.01"
                    value={draft.expected_nozzle_diameter}
                    oninput={(event) =>
                      draft &&
                      (draft = {
                        ...draft,
                        expected_nozzle_diameter: Number(event.currentTarget.value),
                      })}
                  />
                </label>
              </div>
              <Button
                class="mt-4"
                size="sm"
                variant="secondary"
                aria-expanded={advancedOpen}
                onclick={() => (advancedOpen = !advancedOpen)}
              >
                {$t('printerSlicerBindings.advanced')}
              </Button>
              {#if advancedOpen}<div class="mt-3 space-y-3">
                  <div class="grid gap-3 sm:grid-cols-2">
                    <label class="text-sm text-bambu-gray">
                      {$t('printerSlicerBindings.toolIndex')}
                      <input
                        aria-label={$t('printerSlicerBindings.toolIndex')}
                        class={`${inputClass} mt-1 block`}
                        type="number"
                        min="0"
                        value={draft.tool_index ?? 0}
                        oninput={(event) =>
                          draft &&
                          (draft = {
                            ...draft,
                            tool_index: Number(event.currentTarget.value),
                          })}
                      />
                    </label>
                    <label class="text-sm text-bambu-gray">
                      {$t('printerSlicerBindings.rollout')}
                      <select
                        aria-label={$t('printerSlicerBindings.rollout')}
                        class={`${selectClass} mt-1 block w-full`}
                        value={draft.enforcement_state ?? 'shadow'}
                        onchange={(event) =>
                          draft &&
                          (draft = {
                            ...draft,
                            enforcement_state: event.currentTarget.value as 'shadow' | 'enforced',
                          })}
                      >
                        <option value="shadow">{$t('printerSlicerBindings.rolloutShadow')}</option>
                        <option value="enforced">{$t('printerSlicerBindings.rolloutEnforced')}</option>
                      </select>
                    </label>
                  </div>
                  <p class="text-xs text-bambu-gray">{$t('printerSlicerBindings.rolloutShadowHelp')}</p>
                  <p class="text-xs text-bambu-gray">{$t('printerSlicerBindings.rolloutEnforcedHelp')}</p>
                </div>{/if}
              {#if create.error}<p role="alert" class="mt-3 text-sm text-red-400">
                  {errorMessage(create.error, $t('printerSlicerBindings.requestFailed'))}
                </p>{/if}
              <div class="mt-4 flex justify-end gap-2">
                <Button variant="secondary" onclick={() => (draft = null)}>{$t('common.cancel')}</Button>
                <Button
                  onclick={() => draft && create.mutate(draft)}
                  disabled={create.isPending || !draft.profile_id || draft.expected_nozzle_diameter <= 0}
                >
                  {$t('printerSlicerBindings.save')}
                </Button>
              </div>
            </CardContent>
          </Card>
        </div>{/if}

      {#if importCandidate}<ConfirmModal
          title={$t('printerSlicerBindings.confirmImportTitle', {
            preset: importCandidate.presetName,
          })}
          message={$t('printerSlicerBindings.confirmImportMessage', {
            preset: importCandidate.presetName,
          })}
          confirmText={$t('printerSlicerBindings.confirmImportAction')}
          onConfirm={() => {
            if (importCandidate) importStandard.mutate(importCandidate);
            importCandidate = null;
          }}
          onCancel={() => (importCandidate = null)}
        />{/if}

      {#if suggestedDraft}<ConfirmModal
          title={$t('printerSlicerBindings.confirmTitle')}
          message={$t('printerSlicerBindings.confirmMessage')}
          confirmText={$t('printerSlicerBindings.confirmAction')}
          onConfirm={() => {
            draft = suggestedDraft;
            suggestedDraft = null;
          }}
          onCancel={() => (suggestedDraft = null)}
        />{/if}
    </CardContent>
  </Card>{/if}
