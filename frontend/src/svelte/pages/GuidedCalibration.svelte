<script lang="ts">
  import {
    ArrowRight,
    Camera,
    Check,
    Layers,
    Minus,
    Play,
    Plus,
    Save,
    SlidersHorizontal,
    Trash2,
    Upload,
  } from '@lucide/svelte';
  import { api, type CalibrationSession, type FlowPattern, type Printer } from '../../api/client';
  import { getAmsLabel, getGlobalTrayId } from '../../utils/amsHelpers';
  import { defaultTestValues } from '../../utils/calibrationDefaults';
  import { spoolProfileMatches } from '../../utils/calibrationFilaments';
  import '../../pages/calibration-prototype.css';
  import { t } from '../i18n';
  import { url } from '../router';
  import { auth } from '../auth.svelte';
  import { createQuery, createMutation, queryClient } from './inventory/query.svelte';
  import {
    calibrationTests,
    ids,
    fields,
    type Values,
    empty,
    generatingStates,
    flowPatterns,
    isFlowPattern,
    flowRatio,
    rememberName,
    recalledName,
    forgetName,
    spoolLabel,
    byCompatibility,
  } from './slicer/calibration';
  import TestIllustration from './slicer/TestIllustration.svelte';
  import ConfirmModal from './slicer/ConfirmModal.svelte';
  let { printers }: { printers: Printer[] } = $props();
  const search = $derived($url.searchParams);
  function setSearch(params: URLSearchParams, options?: { replace?: boolean }) {
    const target = new URL(location.href);
    target.search = params.toString();
    if (options?.replace) history.replaceState(history.state, '', target);
    else history.pushState(null, '', target);
  }
  const sessionId = $derived(Number(search.get('calibrationSession')) || null);
  const catalogObserver = createQuery(() => ({
    queryKey: ['slicerCatalogProfiles'],
    queryFn: () => api.listSlicerCatalogProfiles(),
  }));
  const catalog = $derived(catalogObserver.current);
  const sessionsObserver = createQuery(() => ({
    queryKey: ['calibrationSessions'],
    queryFn: api.listCalibrationSessions,
  }));
  const sessions = $derived(sessionsObserver.current);
  const currentObserver = createQuery(() => ({
    queryKey: ['calibrationSession', sessionId],
    queryFn: () => api.getCalibrationSession(sessionId!),
    enabled: sessionId !== null,
  }));
  const current = $derived(currentObserver.current);
  const session = $derived(current.data);
  const printerStatusObserver = createQuery(() => ({
    queryKey: ['calibrationPrinterStatus', session?.printer_id],
    queryFn: () => api.getPrinterStatus(session!.printer_id),
    enabled: !!session,
  }));
  const printerStatus = $derived(printerStatusObserver.current);
  const amsTrays = $derived(
    printerStatus.data?.ams.flatMap((unit) =>
      unit.tray
        .filter((item) => item.state !== 9 && !!item.tray_type)
        .map((item) => ({
          value: getGlobalTrayId(unit.id, item.id, false),
          label: `${getAmsLabel(unit.id, unit.tray.length)} · Slot ${item.id + 1} · ${item.tray_sub_brands || item.tray_type}`,
        })),
    ) ?? [],
  );
  const filaments = $derived(
    catalog.data?.filter((profile) => profile.profile_type === 'filament' && !profile.tombstoned) ?? [],
  );
  const processes = $derived(
    catalog.data?.filter((profile) => profile.profile_type === 'process' && !profile.tombstoned) ?? [],
  );
  // Shared account syncs wait for review before they become active. Bundled presets are activated
  // one by one on purpose, so they are not listed as waiting.
  const fullCatalogObserver = createQuery(() => ({
    queryKey: ['slicerCatalogProfiles', 'includeInactive'],
    queryFn: () => api.listSlicerCatalogProfiles({ includeInactive: true }),
    enabled: !sessionId,
  }));
  const fullCatalog = $derived(fullCatalogObserver.current);
  const waitingFilaments = $derived(
    fullCatalog.data?.filter(
      (profile) =>
        profile.profile_type === 'filament' &&
        !profile.tombstoned &&
        profile.source !== 'standard' &&
        !profile.active &&
        profile.review_state !== 'rejected',
    ) ?? [],
  );
  // A new filament profile starts from Orca's generic profile for its material, such as "Generic PLA @System".
  const genericsObserver = createQuery(() => ({
    queryKey: ['calibrationGenericFilaments'],
    queryFn: api.listCalibrationGenericFilaments,
    enabled: !sessionId,
    staleTime: Infinity,
    retry: false,
  }));
  const generics = $derived(genericsObserver.current);
  const genericFor = (material: string | null | undefined) =>
    material
      ? generics.data?.find((name) => name.toLowerCase() === `generic ${material} @system`.toLowerCase())
      : undefined;
  let printerId = $state('');
  let filamentChoice = $state('');
  let nozzle = $state('');
  let index = $state(0);
  let values = $state<Values>(empty);
  let result = $state('');
  let flowPattern = $state<FlowPattern>('yolo');
  let tile = $state('');
  let name = $state('');
  let shareCopy = $state(false);
  let updateProfile = $state(false);
  // Without authentication there is one user, and the server always shares copies.
  const authEnabled = $derived(auth.authEnabled);
  let confirmed = $state(false);
  let bindingId = $state('');
  let processId = $state('');
  let acknowledged = $state(false);
  let plateClear = $state(false);
  let tray = $state('');
  let useAms = $state(false);
  let photoUrl = $state<string | null>(null);
  let confirmDelete = $state(false);
  let openedSession: number | null = null;
  let autoSelected: string | null = null;
  const step = $derived(calibrationTests[index]);
  const id = $derived(step.id);
  // The printer profile is chosen before the session starts, so its nozzle and compatible filaments guide the setup.
  const contextPrinterId = $derived(session?.printer_id ?? (Number(printerId) || null));
  const bindingsObserver = createQuery(() => ({
    queryKey: ['calibrationBindings', contextPrinterId],
    queryFn: () => api.listSlicerCatalogBindings(contextPrinterId!),
    enabled: contextPrinterId !== null,
  }));
  const bindings = $derived(bindingsObserver.current);
  const printerBindings = $derived(
    bindings.data?.filter((binding) => binding.is_active && binding.tool_index === 0) ?? [],
  );
  const availableBindings = $derived(
    session
      ? printerBindings.filter((binding) => binding.expected_nozzle_diameter === session.nozzle_diameter)
      : printerBindings,
  );
  const selectedBinding = $derived(availableBindings.find((binding) => binding.id === Number(bindingId)));
  const classificationObserver = createQuery(() => ({
    queryKey: ['calibrationCompatibility', contextPrinterId, selectedBinding?.id],
    queryFn: () => api.getSlicerCatalogGroups(contextPrinterId!, selectedBinding!.id),
    enabled: contextPrinterId !== null && !!selectedBinding,
  }));
  const classification = $derived(classificationObserver.current);
  const compatibleIds = $derived(
    classification.data
      ? new Set(classification.data.selected_printer.map((profile) => profile.profile_id))
      : null,
  );
  const selectedProfiles = $derived(
    Object.values(classification.data ?? {})
      .flat()
      .filter(
        (profile) =>
          profile.profile_id === Number(processId) || profile.profile_id === session?.filament_profile_id,
      ),
  );
  // Calibration slices with the process and filament chosen here, as the server does, so a binding
  // without usable defaults is not blocked. The selected profiles' readiness still covers the nozzle.
  const bindingReasons = $derived(
    (selectedBinding?.readiness.reason_codes ?? []).filter((reason) => reason !== 'default_unavailable'),
  );
  const bindingState = $derived(bindingReasons.length ? selectedBinding?.readiness.state : 'ready');
  const warnings = $derived([
    ...bindingReasons.map((reason) => reason.replaceAll('_', ' ')),
    ...selectedProfiles.flatMap((profile) => profile.classification.reason_details),
  ]);
  const compatibilityBlocked = $derived(
    bindingState === 'blocked' || selectedProfiles.some((profile) => !profile.classification.selectable),
  );
  const needsAcknowledgement = $derived(
    bindingState === 'acknowledgement_required' ||
      selectedProfiles.some((profile) => profile.classification.acknowledgement_required),
  );
  const inventorySettingsObserver = createQuery(() => ({
    queryKey: ['spoolman-settings'],
    queryFn: api.getSpoolmanSettings,
    staleTime: 300000,
  }));
  const inventorySettings = $derived(inventorySettingsObserver.current);
  const spoolman = $derived(
    inventorySettings.data?.spoolman_enabled === 'true' && !!inventorySettings.data.spoolman_url,
  );
  const spoolsObserver = createQuery(() => ({
    queryKey: [spoolman ? 'spoolman-inventory-spools' : 'inventory-spools'],
    queryFn: () => (spoolman ? api.getSpoolmanInventorySpools(true) : api.getSpools(true)),
    enabled: inventorySettings.isSuccess && !session,
  }));
  const spools = $derived(spoolsObserver.current);
  // Identical spools collapse into one choice.
  const spoolOptions = $derived([
    ...new Map(
      (spools.data ?? [])
        .filter((spool) => !spool.archived_at)
        .flatMap((spool) => {
          const matches = spoolProfileMatches(spool, filaments, compatibleIds ?? new Set());
          if (matches.length)
            return matches.map((profile) => ({
              value: `spool:${spool.id}:${profile.profile_id}`,
              label: `${spoolLabel(spool)} · ${profile.display_name}`,
              name: spoolLabel(spool),
              disabled: false,
              waiting: false,
            }));
          // A spool's own preset waiting for approval is named, so the user approves it instead of starting a duplicate.
          const waiting = spoolProfileMatches(spool, waitingFilaments, new Set())[0];
          const generic = waiting ? undefined : genericFor(spool.material);
          if (generic)
            return [
              {
                value: `spool:${spool.id}:generic:${generic}`,
                label: `${spoolLabel(spool)} · new profile from ${generic}`,
                name: spoolLabel(spool),
                disabled: false,
                waiting: false,
              },
            ];
          return [
            {
              value: `spool:${spool.id}:`,
              name: spoolLabel(spool),
              disabled: true,
              waiting: !!waiting,
              label: `${spoolLabel(spool)} · ${waiting ? `${waiting.display_name} · waiting for approval` : 'no matching slicer profile'}`,
            },
          ];
        })
        .map((option) => [option.label, option] as const),
    ).values(),
  ]);
  // A spool's matching profiles depend on the printer profile, so a choice that is no longer offered stops counting.
  const choiceOffered = $derived(
    !filamentChoice.startsWith('spool:') ||
      spoolOptions.some((option) => option.value === filamentChoice && !option.disabled),
  );
  const filament = $derived(
    choiceOffered
      ? filaments.find((profile) => profile.profile_id === Number(filamentChoice.split(':').at(-1)))
      : undefined,
  );
  const genericChoice = $derived(
    choiceOffered && filamentChoice.includes('generic:')
      ? filamentChoice.slice(filamentChoice.indexOf('generic:') + 'generic:'.length)
      : null,
  );
  const sessionFilament = $derived(
    filaments.find((profile) => profile.profile_id === session?.filament_profile_id),
  );
  // An edit or sync activates a new revision; the session stays pinned to the one it started with.
  const filamentOutdated = $derived(
    !!session &&
      !session.saved_profile_id &&
      !!sessionFilament &&
      sessionFilament.revision_id !== session.filament_revision_id,
  );
  // The profile was removed or deactivated after the session started.
  const filamentUnavailable = $derived(
    !!session && !session.saved_profile_id && catalog.isSuccess && !sessionFilament,
  );
  // Local presets and private copies can take the results. Cloud and bundled profiles come from their source.
  const canUpdate = $derived(sessionFilament?.source === 'local');
  const savesInPlace = $derived(canUpdate && updateProfile);
  const runId = $derived(session?.runs[id]);
  const jobObserver = createQuery(() => ({
    queryKey: ['calibrationJob', runId],
    queryFn: () => api.getSliceJob(runId!),
    enabled: !!runId,
    refetchInterval: (query) =>
      query.state.data && ['completed', 'failed', 'cancelled'].includes(query.state.data.status)
        ? false
        : 1000,
  }));
  const job = $derived(jobObserver.current);
  const printIds = $derived(Object.values(session?.prints ?? {}));
  const isActive = (print: { status: string }) =>
    ['pending', 'starting', 'queued', 'printing'].includes(print.status);
  const printsObserver = createQuery(() => ({
    queryKey: ['calibrationPrints', sessionId, session?.prints],
    queryFn: () => Promise.all(printIds.map((printId) => api.getQueueItem(printId))),
    enabled: printIds.length > 0,
    refetchInterval: (query) =>
      query.state.data?.some(isActive) ? 1000 : false,
  }));
  const prints = $derived(printsObserver.current);
  const activePrint = $derived(prints.data?.find(isActive));
  const printLocked = $derived(!!activePrint || (printIds.length > 0 && !prints.data));
  const currentPrint = $derived(prints.data?.find((print) => print.id === session?.prints[id]));
  const evidenceObserver = createQuery(() => ({
    queryKey: ['calibrationEvidence', sessionId],
    queryFn: () => api.listCalibrationEvidence(sessionId!),
    enabled: !!sessionId,
  }));
  const evidence = $derived(evidenceObserver.current);
  // Photos of a retired test stay in the session's history but no longer describe this step.
  // Photos taken before any test was generated have no run and stay with the step.
  const photos = $derived(
    evidence.data
      ?.filter((photo) => photo.step === id && (photo.run_id === null || photo.run_id === runId))
      .sort((a, b) => Number(b.run_id !== null) - Number(a.run_id !== null)) ?? [],
  );
  const photoObserver = createQuery(() => ({
    queryKey: ['calibrationPhoto', sessionId, photos[0]?.id],
    queryFn: () => api.getCalibrationPhoto(sessionId!, photos[0].id),
    enabled: !!photos[0],
  }));
  const photo = $derived(photoObserver.current);
  const upload = createMutation({
    mutationFn: async ({ file, source }: { file?: Blob; source: 'camera' | 'upload' }) => {
      if (!session) throw new Error('Start a calibration session first');
      const { id: capturedSession, printer_id: printer } = session;
      const stepId = id;
      const image = file ?? (await api.captureCalibrationPhoto(printer));
      await api.uploadCalibrationEvidence(capturedSession, stepId, image, source);
      return capturedSession;
    },
    onSuccess: (capturedSession) => {
      void queryClient.invalidateQueries({ queryKey: ['calibrationEvidence', capturedSession] });
    },
  });
  const revisionObserver = createQuery(() => ({
    queryKey: ['slicerCatalogRevision', session?.filament_revision_id],
    queryFn: () => api.getSlicerCatalogRevision(session!.filament_revision_id),
    enabled: !!session,
  }));
  const revision = $derived(revisionObserver.current);
  const selectSession = (value: string) => {
    const next = new URLSearchParams(search);
    if (value) next.set('calibrationSession', value);
    else next.delete('calibrationSession');
    setSearch(next);
  };
  const mutate = createMutation({
    mutationFn: (action: () => Promise<CalibrationSession>) => action(),
    onSuccess: (saved) => {
      queryClient.setQueryData(['calibrationSession', saved.id], saved);
      void queryClient.invalidateQueries({ queryKey: ['calibrationSessions'] });
      selectSession(String(saved.id));
    },
  });
  const remove = createMutation({
    mutationFn: (target: number) => api.deleteCalibrationSession(target),
    onSuccess: (_, target) => {
      forgetName(target);
      confirmDelete = false;
      queryClient.removeQueries({ queryKey: ['calibrationSession', target] });
      void queryClient.invalidateQueries({ queryKey: ['calibrationSessions'] });
      selectSession('');
    },
  });
  const completed = $derived(ids.filter((key) => session?.results[key] !== undefined).length);
  const firstIncomplete = $derived(ids.findIndex((key) => session?.results[key] === undefined));
  const locked = $derived(
    !session ||
      !!session.saved_profile_id ||
      mutate.isPending ||
      printLocked,
  );
  const limit = $derived(session?.setting_limits[id]);
  const withinLimits = (value: number) =>
    Number.isFinite(value) &&
    value >= Math.max(0, limit?.min ?? 0) &&
    (limit?.max == null || value <= limit.max) &&
    (limit?.item_type !== 'int' || Number.isInteger(value)) &&
    (['pressure_advance', 'retraction'].includes(id) || value > 0);
  const validResult = $derived(result.trim() !== '' && withinLimits(Number(result)));
  const intervals = $derived((Number(values.highest) - Number(values.lowest)) / Number(values.increment));
  const lastValue = $derived(Number(values.lowest) + Math.round(intervals) * Number(values.increment));
  const reachesHighest = $derived(
    Number.isFinite(intervals) &&
      Math.abs(lastValue - Number(values.highest)) <= Math.abs(Number(values.highest)) * Number.EPSILON,
  );
  const validRange = $derived(
    id === 'flow_rate'
      ? values.baseline.trim() !== '' &&
          withinLimits(Number(values.baseline)) &&
          flowPatterns[flowPattern].labels.every((label) =>
            withinLimits(flowRatio(flowPattern, Number(values.baseline), label)),
          )
      : Object.values(values).every((value) => value.trim() !== '' && Number.isFinite(Number(value))) &&
          ['lowest', 'highest', 'baseline'].every((key) =>
            withinLimits(Number(values[key as keyof typeof values])),
          ) &&
          Number(values.highest) > Number(values.lowest) &&
          Number(values.increment) > 0 &&
          Number(values.increment) <= Number(values.highest) - Number(values.lowest) &&
          reachesHighest &&
          (id !== 'temperature' ||
            (Number(values.increment) === 5 &&
              Number(values.lowest) % 5 === 0 &&
              Number(values.highest) % 5 === 0 &&
              Number(values.lowest) >= 5 &&
              Number(values.highest) <= 350)),
  );
  // The filament's temperature range is a recommendation, as in OrcaSlicer, so going above it only warns.
  const recommendedMax = $derived(limit?.recommended_max);
  const aboveRecommended = $derived(
    recommendedMax != null &&
      [values.highest, values.baseline].some((value) => Number(value) > recommendedMax),
  );
  const savedParameters = $derived(session?.parameters[id]);
  const legacyParameters = $derived(
    !!savedParameters &&
      (id === 'flow_rate'
        ? !('flow_pattern' in savedParameters)
        : id === 'temperature' &&
          'increment' in savedParameters &&
          (savedParameters.increment !== 5 ||
            savedParameters.lowest % 5 !== 0 ||
            savedParameters.highest % 5 !== 0 ||
            savedParameters.lowest < 5 ||
            savedParameters.highest > 350)),
  );
  const valuesChanged = $derived(
    !savedParameters ||
      legacyParameters ||
      (id === 'flow_rate'
        ? !('flow_pattern' in savedParameters) ||
          savedParameters.flow_pattern !== flowPattern ||
          savedParameters.baseline !== Number(values.baseline)
        : !('lowest' in savedParameters) ||
          fields.some(
            (field) =>
              values[field.key].trim() === '' || Number(values[field.key]) !== savedParameters[field.key],
          )),
  );
  // Tests generated under an older sidecar protocol printed different geometry.
  const outdatedRun = $derived(job.data?.status === 'completed' && job.data.calibration_contract !== '3');
  const savedFlow = $derived(session?.parameters.flow_rate);
  const tilePattern = $derived(
    savedFlow && 'flow_pattern' in savedFlow ? flowPatterns[savedFlow.flow_pattern] : null,
  );
  const savedResult = $derived(session?.results[id]);
  const earlierMissing = $derived(ids.slice(0, index).some((key) => session?.results[key] === undefined));
  const generateBlocker = $derived(
    !session
      ? null
      : session.saved_profile_id
        ? 'This session is saved. Start a new calibration to generate tests.'
        : activePrint
          ? 'Wait for the test print to finish.'
          : filamentOutdated
            ? 'Switch to the current filament version first.'
            : filamentUnavailable
              ? 'The filament profile was removed from the catalog.'
              : earlierMissing
                ? 'Record the results of the earlier steps first.'
                : bindings.isLoading
                  ? 'Loading printer profiles…'
                  : !printerBindings.length
                    ? 'Set up a slicer printer profile for this printer first.'
                    : !availableBindings.length
                      ? 'No printer profile matches this session’s nozzle.'
                      : !selectedBinding
                        ? 'Choose a printer profile.'
                        : // A binding's default process may have been removed from the catalog since.
                          !processes.some((profile) => profile.profile_id === Number(processId))
                          ? 'Choose a process.'
                          : valuesChanged
                            ? 'Save the test values first.'
                            : !classification.data
                              ? 'Checking profile compatibility…'
                              : compatibilityBlocked
                                ? 'The selected profiles are not compatible with this printer.'
                                : needsAcknowledgement && !acknowledged
                                  ? 'Confirm the profile warnings in the sidebar.'
                                  : job.data && generatingStates.includes(job.data.status)
                                    ? 'The test is being generated.'
                                    : null,
  );
  const printBlocker = $derived(
    !session || session.saved_profile_id || activePrint
      ? null
      : filamentOutdated
        ? 'Switch to the current filament version first.'
        : valuesChanged
          ? 'Save the test values and generate the test.'
          : job.data?.status !== 'completed'
            ? 'Generate the test before printing.'
            : outdatedRun
              ? 'Generate the test again with Orca calibration models.'
              : useAms && (!tray || !amsTrays.some((item) => item.value === Number(tray)))
                ? 'Choose the AMS slot that holds this filament.'
                : !plateClear
                  ? 'Confirm that the plate is clear and the filament is loaded.'
                  : null,
  );
  const contextPrinter = $derived(printers.find((printer) => printer.id === contextPrinterId));
  const chooseBinding = (value: string) => {
    bindingId = value;
    processId = String(
      availableBindings.find((binding) => binding.id === Number(value))?.default_process_profile_id ?? '',
    );
    acknowledged = false;
  };
  $effect(() => {
    if (session && openedSession !== session.id) {
      openedSession = session.id;
      name = recalledName(session.id) ?? '';
      updateProfile = false;
      shareCopy = false;
      useAms = false;
      tray = '';
      const next = ids.findIndex((key) => session.results[key] === undefined);
      index = next < 0 ? ids.length - 1 : next;
      confirmed = false;
    } else if (!sessionId) {
      openedSession = null;
      index = 0;
      confirmed = false;
    }
  });
  // A printer usually has one profile per nozzle, so pick it instead of making the user hunt for it.
  // Only once per printer and session, so the user can clear it to record a different nozzle by hand.
  const onlyBinding = $derived(availableBindings.length === 1 ? availableBindings[0] : undefined);
  const autoSelectKey = $derived(`${contextPrinterId}:${session?.id ?? ''}`);
  $effect(() => {
    if (autoSelected === autoSelectKey || (!onlyBinding && !selectedBinding)) return;
    // A profile carried into a new session counts as its one automatic choice.
    autoSelected = autoSelectKey;
    if (onlyBinding && !selectedBinding) {
      bindingId = String(onlyBinding.id);
      processId = processId || String(onlyBinding.default_process_profile_id ?? '');
      acknowledged = false;
    }
  });
  $effect(() => {
    const saved = session?.parameters[id];
    const defaults =
      saved && 'lowest' in saved && !legacyParameters
        ? {
            lowest: String(saved.lowest),
            highest: String(saved.highest),
            increment: String(saved.increment),
            baseline: String(saved.baseline),
          }
        : defaultTestValues(id, step.field, revision.data?.content, session?.setting_limits.temperature?.max);
    if (id === 'flow_rate') {
      flowPattern = saved && 'flow_pattern' in saved ? saved.flow_pattern : 'yolo';
    }
    values = id === 'flow_rate' && saved ? { ...defaults, baseline: String(saved.baseline) } : defaults;
    tile = '';
  });
  $effect(() => {
    void id;
    void sessionId;
    result = savedResult === undefined ? '' : String(savedResult);
  });
  $effect(() => {
    if (!photo.data) {
      photoUrl = null;
      return;
    }
    const url = URL.createObjectURL(photo.data);
    photoUrl = url;
    return () => URL.revokeObjectURL(url);
  });
  $effect(() => {
    void sessionId;
    void index;
    void runId;
    void currentPrint?.status;
    plateClear = false;
  });
  const goTo = (next: number) => {
    index = next;
    confirmed = false;
    mutate.reset();
  };
  const record = () => {
    if (session && validResult)
      mutate.mutate(
        () =>
          api.recordCalibrationResult(session.id, id, { version: session.version, value: Number(result) }),
        { onSuccess: () => (confirmed = true) },
      );
  };
  const error = $derived(
    mutate.error ??
      remove.error ??
      upload.error ??
      current.error ??
      sessions.error ??
      catalog.error ??
      revision.error ??
      bindings.error ??
      job.error ??
      prints.error ??
      evidence.error ??
      photo.error ??
      printerStatus.error ??
      classification.error ??
      // The generic list only serves starting a new session.
      (!sessionId ? generics.error : null),
  );
</script>

{#snippet setupLink()}{#if contextPrinterId !== null}
    <a class="cal-text-button" href={`/#slicer-binding-${contextPrinterId}`}>
      Set up printer profiles on the Printers page
    </a>
  {/if}
{/snippet}
{#snippet control(field: (typeof fields)[number])}{@const amount = Number(values.increment)}
  {@const canStep =
    !locked && values[field.key] !== '' && Number.isFinite(Number(values[field.key])) && amount > 0}
  <div class="cal-stepper-field">
    <label>
      <span>{field.label}</span><span class="cal-input-value">
        <input
          type="number"
          step={canStep ? amount : 'any'}
          disabled={locked}
          aria-label={field.label + ' (' + step.unit + ')'}
          value={values[field.key]}
          oninput={(event) => (values = { ...values, [field.key]: event.currentTarget.value })}
        /><span>{step.unit}</span>
      </span>
    </label>
    <div class="cal-stepper-buttons">
      {#each [-1, 1] as direction (direction)}
        <button
          class="cal-stepper-button"
          disabled={!canStep}
          aria-label={(direction < 0 ? 'Decrease' : 'Increase') + ' ' + field.label.toLowerCase()}
          onclick={(event) => {
            const input = event.currentTarget.closest('.cal-stepper-field')?.querySelector('input');
            if (input) {
              if (direction < 0) input.stepDown();
              else input.stepUp();
              values = { ...values, [field.key]: input.value };
            }
          }}
        >
          {#if direction < 0}
            <Minus size={17} />
          {:else}
            <Plus size={17} />
          {/if}
        </button>
      {/each}
    </div>
  </div>
{/snippet}
<div class="cal-prototype cal-variant-b cal-live">
  <div class="cal-heading"><h1>Filament calibration</h1></div>
  {#if error}
    <p class="cal-error" role="alert">{error.message}</p>
  {/if}
  {#if prints.error}
    <button disabled={prints.isFetching} onclick={() => void prints.refetch()}>{$t('common.retry')}</button>
  {/if}
  {#if filamentOutdated && session && sessionFilament}
    <div class="cal-notice" role="status">
      <p>
        {sessionFilament.display_name} changed after this session started. Switch to the current version to continue.
        Your results stay, and tests generated for the old version are removed.
      </p>
      <button
        class="cal-button cal-secondary"
        disabled={mutate.isPending || printLocked}
        onclick={() =>
          mutate.mutate(() =>
            api.switchCalibrationFilamentRevision(session.id, { version: session.version }),
          )}
      >
        Use current filament version
      </button>
    </div>
  {/if}
  {#if filamentUnavailable}
    <div class="cal-notice" role="status">
      <p>
        This session&apos;s filament profile is no longer available, so it cannot generate tests or save a
        calibrated copy. You can still record results.
      </p>
    </div>
  {/if}
  <div class="cal-companion">
    <div class="cal-companion-main">
      <nav class="cal-steps" aria-label="Calibration steps">
        {#each calibrationTests as item, position (item.field)}
          <button
            disabled={!session || mutate.isPending || (firstIncomplete >= 0 && position > firstIncomplete)}
            onclick={() => goTo(position)}
            class={'cal-step ' + (position === index ? 'is-active' : '')}
            aria-current={position === index ? 'step' : undefined}
          >
            <span class="cal-step-number">
              {#if session?.results[ids[position]] !== undefined}
                <Check size={14} />
              {:else}
                {position + 1}
              {/if}
            </span>
            <span class="cal-step-text">
              <strong>{item.name}</strong><small>
                {session?.results[ids[position]] !== undefined
                  ? session.results[ids[position]] + ' ' + item.unit
                  : 'Not calibrated'}
              </small>
            </span>
          </button>
        {/each}
      </nav>
      <section class="cal-work cal-card-b" aria-label={step.name + ' calibration'}>
        <header class="cal-work-heading">
          <div class="cal-work-title">
            <h2>{step.name}</h2>
            <span class="cal-step-count">Step {index + 1} of {ids.length}</span>
          </div>
          <p>{step.purpose}</p>
        </header>
        {#if confirmed}
          <div class="cal-confirmed">
            <span class="cal-result-status">Result recorded</span>
            <h3>{session?.results[id]} <span>{step.unit}</span></h3>
            {#if index < ids.length - 1}
              <button class="cal-button cal-primary" onclick={() => goTo(index + 1)}>
                Next: {calibrationTests[index + 1].name}
                <ArrowRight size={16} />
              </button>
            {/if} <button class="cal-text-button" onclick={() => (confirmed = false)}>Edit result</button>
          </div>
        {:else}
          <div class="cal-inspector-layout">
            <div class="cal-model">
              <div class="cal-art">
                {#if photoUrl}<img
                    src={photoUrl}
                    alt={'Your ' + step.name.toLowerCase() + ' test'}
                    class="cal-review-photo"
                  />
                {:else}
                  <TestIllustration step={index} />
                {/if}
                <span class="cal-art-caption">{photoUrl ? 'Your test photo' : 'Reference illustration'}</span>
              </div>
              <p>{step.look}</p>
              {#if session?.parameters[id] && !legacyParameters && job.data?.status === 'completed' && !outdatedRun}
                <p class="cal-caption">
                  {id === 'temperature'
                    ? `Hottest section at the bottom: ${session.parameters.temperature?.highest} °C. Each section is 10 mm tall. Count sections upward, subtracting 5 °C each time.`
                    : id === 'flow_rate'
                      ? 'Choose the modifier printed on the best tile. The result is stored as an absolute flow ratio.'
                      : id === 'pressure_advance'
                        ? 'Measure height from the base in mm. PA = lowest value + whole mm × step size.'
                        : id === 'retraction'
                          ? 'Measure height from the base in mm. Retraction = lowest value + whole mm above 0.4 mm × step size.'
                          : 'Measure height from the base in mm. Flow = lowest value + whole mm × step size.'}
                </p>
              {/if}
              <div class="cal-evidence-actions">
                <button
                  class="cal-button cal-secondary"
                  disabled={!session || !!session.saved_profile_id || upload.isPending}
                  onclick={() => upload.mutate({ source: 'camera' })}
                >
                  <Camera size={15} />Capture photo
                </button>
                <label class="cal-button cal-secondary cal-upload">
                  <Upload size={15} />Upload photo<input
                    type="file"
                    accept="image/jpeg,image/png,image/webp"
                    disabled={!session || !!session.saved_profile_id || upload.isPending}
                    onchange={(event) => {
                      const file = event.currentTarget.files?.[0];
                      if (file) upload.mutate({ file, source: 'upload' });
                      event.currentTarget.value = '';
                    }}
                  />
                </label>
              </div>
              <p class="cal-caption">
                {upload.isPending
                  ? 'Saving photo…'
                  : photos.length
                    ? 'Photo saved with this step. Choose the result yourself.'
                    : 'Capture the printer camera or upload a close-up for review.'}
              </p>
              {#if job.data}
                <p class="cal-caption" role="status">
                  {job.data.status === 'completed'
                    ? outdatedRun
                      ? 'This test was generated before Orca calibration models. Generate it again.'
                      : 'Test generated. Ready to print.'
                    : job.data.status === 'failed'
                      ? job.data.error_detail
                      : 'Generating test: ' + (job.data.progress?.total_percent ?? 0) + '%'}
                </p>
              {/if}
              {#if currentPrint}
                <p class="cal-caption" role="status">
                  {currentPrint.status === 'completed'
                    ? 'Print completed. Review the test and record your result.'
                    : 'Test print: ' + currentPrint.status}{currentPrint.error_message
                    ? '. ' + currentPrint.error_message
                    : ''}
                </p>
              {/if}
              {#if activePrint}
                <a class="cal-text-button" href={'/queue'}>View print queue</a>
              {/if}
            </div>
            <div class="cal-inspector-controls">
              <section class="cal-advanced" aria-label="Advanced calibration settings">
                <div class="cal-advanced-heading">
                  <SlidersHorizontal size={15} />
                  <h3>Advanced</h3>
                </div>
                <div class="cal-advanced-body">
                  {#if legacyParameters}
                    <p role="alert">Re-enter test values for this step to use Orca calibration models.</p>
                  {/if}
                  {#if id === 'flow_rate'}
                    <label class="cal-flow-pattern">
                      Flow pattern<select
                        aria-label="Flow pattern"
                        value={flowPattern}
                        disabled={locked}
                        onchange={(event) => {
                          if (isFlowPattern(event.currentTarget.value))
                            flowPattern = event.currentTarget.value;
                        }}
                      >
                        {#each Object.entries(flowPatterns) as [key, pattern] (key)}
                          <option value={key}>{pattern.name}</option>
                        {/each}
                      </select>
                    </label>
                    <p class="cal-caption">
                      Pass 2 follows pass 1. Use the pass 1 result as the new baseline and save test values
                      again.
                    </p>
                    <p class="cal-caption">
                      {flowPatterns[flowPattern].additive
                        ? 'Flow ratio = baseline + printed modifier.'
                        : 'Flow ratio = baseline × (1 + printed modifier / 100).'}
                    </p>
                    {@render control(fields[3])}{:else}
                    <fieldset class="cal-range-editor">
                      <legend>Test range</legend>
                      <div class="cal-range-pair">
                        {#each fields.slice(0, 2) as field (field.key)}{@render control(field)}
                        {/each}
                      </div>
                    </fieldset>
                    <div class="cal-range-adjustments">
                      {#each fields.slice(2) as field (field.key)}{@render control(field)}
                      {/each}
                    </div>
                  {/if}
                  <button
                    class="cal-button cal-secondary"
                    disabled={locked || !validRange}
                    onclick={() => {
                      if (session)
                        mutate.mutate(() =>
                          api.updateCalibrationParameters(session.id, id, {
                            version: session.version,
                            baseline: Number(values.baseline),
                            ...(id === 'flow_rate'
                              ? { flow_pattern: flowPattern }
                              : {
                                  lowest: Number(values.lowest),
                                  highest: Number(values.highest),
                                  increment: Number(values.increment),
                                }),
                          }),
                        );
                    }}
                  >
                    Save test values
                  </button>
                  {#if values.highest && values.lowest && values.increment && !reachesHighest}
                    <p class="cal-caption">Step size must reach the highest test value.</p>
                  {/if}
                  {#if id === 'temperature'}
                    <p class="cal-caption">
                      Use 5 °C steps and bounds that are multiples of 5, from 5 to 350 °C.
                    </p>
                  {/if}
                  {#if limit}
                    <p class="cal-caption">
                      {limit.item_type === 'int' ? 'Whole numbers' : 'Numeric values'}{limit.max == null
                        ? ''
                        : `, up to ${limit.max} ${step.unit}`}.
                    </p>
                  {/if}
                  {#if aboveRecommended}
                    <p class="cal-caption" role="status">
                      Above this filament’s recommended maximum of {recommendedMax}
                      {step.unit}. Check that the filament can take it.
                    </p>
                  {/if}
                  <button
                    class="cal-button cal-secondary"
                    disabled={locked || !!generateBlocker}
                    onclick={() => {
                      if (session && selectedBinding)
                        mutate.mutate(() =>
                          api.generateCalibrationTest(session.id, id, {
                            version: session.version,
                            binding_id: selectedBinding.id,
                            process_profile_id: Number(processId),
                            acknowledge_compatibility: acknowledged,
                          }),
                        );
                    }}
                  >
                    <Layers size={15} />Generate test
                  </button>
                  {#if generateBlocker}
                    <p class="cal-caption">{generateBlocker}</p>
                  {/if}
                  <div class="cal-result-editor">
                    {#if id === 'flow_rate'}
                      <label class="cal-flow-tile">
                        Which labelled tile looks best?<select
                          value={tile}
                          disabled={locked || valuesChanged || !tilePattern}
                          onchange={(event) => {
                            tile = event.currentTarget.value;
                            if (
                              event.currentTarget.value !== '' &&
                              savedFlow &&
                              'flow_pattern' in savedFlow
                            ) {
                              result = String(
                                flowRatio(
                                  savedFlow.flow_pattern,
                                  savedFlow.baseline,
                                  Number(event.currentTarget.value),
                                ),
                              );
                            }
                          }}
                        >
                          <option value="">Choose tile label</option>
                          {#each tilePattern?.labels as label (label)}
                            <option value={String(label)}>{label > 0 ? '+' : ''}{label}</option>
                          {/each}
                        </select>
                      </label>
                    {/if}
                    <label>
                      <span>Custom result</span><span class="cal-input-value">
                        <input
                          type="number"
                          step="any"
                          value={result}
                          disabled={locked}
                          aria-label={'Custom result (' + step.unit + ')'}
                          placeholder="Your value"
                          oninput={(event) => (result = event.currentTarget.value)}
                        /><span>{step.unit}</span>
                      </span>
                    </label>
                    <button
                      class="cal-button cal-secondary"
                      disabled={locked || !validResult}
                      onclick={record}
                    >
                      <Check size={15} />Use value
                    </button>
                    <p class="cal-caption">
                      {activePrint
                        ? 'Wait for this print to finish before recording a result.'
                        : 'Record a result with or without printing a test.'}
                    </p>
                    {#if completed > index + 1}
                      <p class="cal-caption">Changing this result clears the later results.</p>
                    {/if}
                  </div>
                </div>
              </section>
              <div class="cal-print-actions">
                <label class="cal-check">
                  <input
                    type="checkbox"
                    checked={plateClear}
                    disabled={locked || valuesChanged || job.data?.status !== 'completed'}
                    onchange={(event) => (plateClear = event.currentTarget.checked)}
                  /><span>Plate clear. Correct filament loaded.</span>
                </label>
                <button
                  class="cal-button cal-primary"
                  disabled={locked || !!printBlocker}
                  onclick={() => {
                    if (session)
                      mutate.mutate(() =>
                        api.printCalibrationTest(session.id, id, {
                          version: session.version,
                          plate_clear: true,
                          use_ams: useAms,
                          ams_mapping: useAms ? [Number(tray)] : null,
                        }),
                      );
                  }}
                >
                  <Play size={15} />Print test
                </button>
                {#if printBlocker}
                  <p class="cal-caption">{printBlocker}</p>
                {/if}
              </div>
            </div>
          </div>
        {/if}
      </section>
    </div>
    <aside class="cal-companion-sidebar">
      <div class="cal-context-heading"><h3>Calibrating for</h3></div>
      <section class="cal-context" aria-label="Calibration context">
        <label>
          Resume session<select
            value={sessionId ?? ''}
            disabled={mutate.isPending}
            onchange={(event) => selectSession(event.currentTarget.value)}
          >
            <option value="">New calibration</option>
            {#each sessions.data as item (item.id)}
              <option value={item.id}>
                #{item.id} · {printers.find((printer) => printer.id === item.printer_id)?.name ?? 'Printer'} · {filaments.find(
                  (profile) => profile.profile_id === item.filament_profile_id,
                )?.display_name ?? 'Filament'} · {item.saved_profile_id ? 'Saved' : 'In progress'}
              </option>
            {/each}
          </select>
        </label>
        {#if session}
          <button
            class="cal-text-button"
            disabled={mutate.isPending || remove.isPending || printLocked}
            onclick={() => (confirmDelete = true)}
          >
            <Trash2 size={15} />Delete session
          </button>
        {/if}
        <label>
          Printer<select
            aria-label="Printer"
            disabled={!!session || mutate.isPending}
            value={String(session?.printer_id ?? printerId)}
            onchange={(event) => {
              printerId = event.currentTarget.value;
              bindingId = '';
              processId = '';
              filamentChoice = '';
              acknowledged = false;
            }}
          >
            <option value="">Choose printer</option>
            {#each printers as printer (printer.id)}
              <option value={String(printer.id)}>{printer.name}</option>
            {/each}
          </select>
        </label>
        {#if contextPrinterId !== null}
          <label>
            Printer profile<select
              aria-label="Printer profile"
              value={bindingId}
              disabled={(!!session && locked) || mutate.isPending}
              onchange={(event) => chooseBinding(event.currentTarget.value)}
            >
              <option value="">
                {availableBindings.length ? 'Choose printer profile' : 'No printer profile'}
              </option>
              {#each availableBindings as binding (binding.id)}
                <option value={String(binding.id)}>
                  {binding.profile_name} · {binding.expected_nozzle_diameter} mm
                </option>
              {/each}
            </select>
          </label>
        {/if}
        {#if bindings.isSuccess && !printerBindings.length}
          <p class="cal-caption">
            {contextPrinter?.name ?? 'This printer'} has no slicer printer profile, so tests cannot be generated
            yet. You can still record results by hand. {@render setupLink()}
          </p>
        {/if}
        {#if session && printerBindings.length > 0 && !availableBindings.length}
          <p class="cal-caption">
            This session uses a {session.nozzle_diameter} mm nozzle, but the printer profiles expect {[
              ...new Set(printerBindings.map((binding) => binding.expected_nozzle_diameter)),
            ].join(' or ')} mm. Start a new calibration with the matching nozzle, or add a profile for this nozzle.
            {@render setupLink()}
          </p>
        {/if}
        <label>
          Nozzle (mm)<input
            type="number"
            step="0.01"
            disabled={!!session || !!selectedBinding || mutate.isPending}
            value={session?.nozzle_diameter ?? selectedBinding?.expected_nozzle_diameter ?? nozzle}
            oninput={(event) => (nozzle = event.currentTarget.value)}
            aria-label="Nozzle diameter (mm)"
          />
        </label>
        <label>
          Filament<select
            aria-label="Filament"
            disabled={!!session || mutate.isPending}
            value={session ? `profile:${session.filament_profile_id}` : choiceOffered ? filamentChoice : ''}
            onchange={(event) => {
              const choice = event.currentTarget.value;
              filamentChoice = choice;
              const spool = spoolOptions.find((option) => option.value === choice);
              const profile = filaments.find((item) => item.profile_id === Number(choice.split(':').at(-1)));
              // A new profile gets its own name, not the generic profile's.
              name = choice.includes('generic:')
                ? (spool?.name ?? '')
                : (spool?.name ?? profile?.display_name ?? 'Filament') + ' calibrated';
            }}
          >
            <option value="">Choose filament</option>
            {#if session && !sessionFilament}
              <option value={`profile:${session.filament_profile_id}`}>
                Filament #{session.filament_profile_id}
              </option>
            {/if}
            {#if !session && spoolOptions.length > 0}<optgroup label="Your filament inventory">
                {#each spoolOptions as option (option.value)}
                  <option value={option.value} disabled={option.disabled}>{option.label}</option>
                {/each}
              </optgroup>
            {/if}
            {#if !session && !!generics.data?.length}<optgroup label="New filament profile">
                {#each generics.data as generic (generic)}
                  <option value={`generic:${generic}`}>New profile from {generic}</option>
                {/each}
              </optgroup>
            {/if}
            {#each byCompatibility(filaments, compatibleIds, 'filament') as group (group.label)}<optgroup
                label={group.label}
              >
                {#each group.profiles as profile (profile.profile_id)}
                  <option value={`profile:${profile.profile_id}`}>{profile.display_name}</option>
                {/each}
              </optgroup>
            {/each}
            {#if !session && waitingFilaments.length > 0}<optgroup label="Waiting for approval">
                {#each waitingFilaments as profile (profile.profile_id)}
                  <option value={`profile:${profile.profile_id}`} disabled>{profile.display_name}</option>
                {/each}
              </optgroup>
            {/if}
          </select>
        </label>
        {#if !session && genericChoice}
          <label>
            New profile name<input
              type="text"
              value={name}
              disabled={mutate.isPending}
              oninput={(event) => (name = event.currentTarget.value)}
            />
          </label>
          <p class="cal-caption">
            Calibration starts from {genericChoice} and saves your results as this new profile.
          </p>
        {/if}
        {#if !session && spoolOptions.some((option) => option.disabled && !option.waiting)}
          <p class="cal-caption">
            Spools appear as choices when their slicer preset is in the profile catalog.
          </p>
        {/if}
        {#if !session && waitingFilaments.length > 0}
          <p class="cal-caption">
            Synced filament presets can be calibrated after they are approved and activated. <a
              class="cal-text-button"
              href={'/profiles?tab=catalog'}
            >
              Review them in the Shared catalog
            </a>
          </p>
        {/if}
        {#if session}
          <label>
            Process<select
              aria-label="Process"
              value={processId}
              disabled={locked}
              onchange={(event) => {
                processId = event.currentTarget.value;
                acknowledged = false;
              }}
            >
              <option value="">Choose process</option>
              {#each byCompatibility(processes, compatibleIds, 'process') as group (group.label)}<optgroup
                  label={group.label}
                >
                  {#each group.profiles as profile (profile.profile_id)}
                    <option value={String(profile.profile_id)}>{profile.display_name}</option>
                  {/each}
                </optgroup>
              {/each}
            </select>
          </label>
        {/if}
        {#if warnings.length > 0}
          <p class="cal-caption" role="status">{[...new Set(warnings)].join('. ')}.</p>
        {/if}
        {#if session && needsAcknowledgement && !compatibilityBlocked}
          <label class="cal-check">
            <input
              type="checkbox"
              checked={acknowledged}
              disabled={locked}
              onchange={(event) => (acknowledged = event.currentTarget.checked)}
            /><span>I checked these warnings and confirm the selected profiles.</span>
          </label>
        {/if}
        {#if session && contextPrinter?.provider === 'bambu'}
          <label class="cal-check">
            <input
              type="checkbox"
              checked={useAms}
              disabled={locked}
              onchange={(event) => (useAms = event.currentTarget.checked)}
            /><span>Use AMS</span>
          </label>
          {#if useAms}
            <label>
              Filament slot<select
                value={tray}
                disabled={locked}
                onchange={(event) => (tray = event.currentTarget.value)}
              >
                <option value="">Choose loaded filament</option>
                {#each amsTrays as item (item.value)}
                  <option value={String(item.value)}>{item.label}</option>
                {/each}
              </select>
            </label>
          {/if}
          {#if !useAms}
            <p class="cal-caption">Load this filament on the external spool holder.</p>
          {/if}
        {/if}
        {#if !session}
          <button
            class="cal-button cal-primary"
            disabled={!printerId ||
              !(filament || (genericChoice && name.trim())) ||
              !(Number(selectedBinding?.expected_nozzle_diameter ?? nozzle) > 0) ||
              mutate.isPending}
            onclick={() => {
              // Starting from a generic filament activates it in the catalog, which the session then shows.
              if (genericChoice)
                mutate.mutate(
                  () =>
                    api.createCalibrationSession({
                      printer_id: Number(printerId),
                      generic_filament: genericChoice,
                      nozzle_diameter: Number(selectedBinding?.expected_nozzle_diameter ?? nozzle),
                    }),
                  {
                    onSuccess: (saved) => {
                      rememberName(saved.id, name);
                      void queryClient.invalidateQueries({ queryKey: ['slicerCatalogProfiles'] });
                    },
                  },
                );
              else if (filament)
                mutate.mutate(
                  () =>
                    api.createCalibrationSession({
                      printer_id: Number(printerId),
                      filament_profile_id: filament.profile_id,
                      filament_revision_id: filament.revision_id,
                      nozzle_diameter: Number(selectedBinding?.expected_nozzle_diameter ?? nozzle),
                    }),
                  { onSuccess: (saved) => rememberName(saved.id, name) },
                );
            }}
          >
            Start calibration
          </button>
        {/if}
      </section>
      <section class="cal-summary" aria-label="Profile preview">
        <div class="cal-between">
          <h3>Your profile</h3>
          <span>{completed} of {ids.length}</span>
        </div>
        <dl>
          {#each calibrationTests as item, position (item.field)}
            <div>
              <dt>{item.name}</dt>
              <dd>
                {session?.results[ids[position]] !== undefined
                  ? session.results[ids[position]] + ' ' + item.unit
                  : '—'}
              </dd>
            </div>
          {/each}
        </dl>
        {#if canUpdate && sessionFilament && !session?.saved_profile_id}
          <div role="radiogroup" aria-label="Save results to">
            <label class="cal-check">
              <input
                type="radio"
                name="calibration-save-target"
                checked={updateProfile}
                disabled={locked}
                onchange={() => (updateProfile = true)}
              /><span>Update {sessionFilament.display_name}</span>
            </label>
            <label class="cal-check">
              <input
                type="radio"
                name="calibration-save-target"
                checked={!updateProfile}
                disabled={locked}
                onchange={() => (updateProfile = false)}
              /><span>Save as a new profile</span>
            </label>
          </div>
        {/if}
        {#if !savesInPlace}
          <label class="cal-profile-name">
            Profile name<input
              type="text"
              value={name}
              disabled={locked}
              oninput={(event) => {
                name = event.currentTarget.value;
                if (session) rememberName(session.id, event.currentTarget.value);
              }}
            />
          </label>
          {#if authEnabled}
            <label class="cal-check">
              <input
                type="checkbox"
                checked={shareCopy}
                disabled={locked}
                onchange={(event) => (shareCopy = event.currentTarget.checked)}
              /><span>Share with everyone on this installation</span>
            </label>
          {/if}
          {#if !session?.saved_profile_id}
            <p class="cal-caption">
              {authEnabled
                ? 'Without sharing, only you can use the new profile. A shared profile becomes a local preset for every user.'
                : 'The new profile is saved as a local preset.'}
            </p>
          {/if}
        {/if}
        <button
          class="cal-button cal-secondary"
          disabled={locked ||
            completed !== ids.length ||
            (!savesInPlace && !name.trim()) ||
            filamentOutdated ||
            filamentUnavailable}
          onclick={() => {
            if (session)
              mutate.mutate(
                () =>
                  api.saveCalibrationProfile(session.id, {
                    version: session.version,
                    name,
                    share_local_copy: shareCopy,
                    update_profile: savesInPlace,
                  }),
                {
                  onSuccess: () => {
                    forgetName(session.id);
                    void queryClient.invalidateQueries({ queryKey: ['slicerCatalogProfiles'] });
                  },
                },
              );
          }}
        >
          <Save size={15} />{session?.saved_profile_id
            ? 'Profile saved'
            : savesInPlace
              ? 'Update profile'
              : 'Save new profile'}
        </button>
        <p class="cal-caption">
          {session?.saved_profile_id === session?.filament_profile_id && session
            ? 'Updated this profile. Its earlier versions stay in the catalog history.'
            : session?.saved_profile_id
              ? 'Saved profile #' + session.saved_profile_id + '. Your original remains intact.'
              : savesInPlace
                ? 'Writes your results into this profile. Its earlier version stays in the catalog history.'
                : 'A new profile keeps your original preset intact.'}
        </p>
      </section>
    </aside>
  </div>
  {#if confirmDelete && session}
    <ConfirmModal
      title="Delete calibration session?"
      variant="danger"
      confirmText="Delete session"
      message="This removes the session, its photos, and its generated tests. Saved profile copies stay in the catalog."
      isLoading={remove.isPending}
      onConfirm={() => remove.mutate(session.id)}
      onCancel={() => (confirmDelete = false)}
    />
  {/if}
</div>
