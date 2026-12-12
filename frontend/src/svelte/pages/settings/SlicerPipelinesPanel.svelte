<script lang="ts">
  import { Loader2, Search, Workflow } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import Card from './Card.svelte';
  import CardContent from './CardContent.svelte';
  import CardHeader from './CardHeader.svelte';
  import PipelineRow from './PipelineRow.svelte';
  import { t } from '../../i18n';
  import { showToast } from '../../toast.svelte';
  import { queryClient, createQuery, createMutation as mutation } from '../inventory/query.svelte';

  const listRequest = createQuery(() => ({
    queryKey: ['slicer-pipelines'],
    queryFn: () => api.listSlicerPipelines(),
    refetchInterval: 15_000,
  }));
  const { data: list, isLoading, error } = $derived(listRequest.current);

  // The unified presets endpoint is the source of pretty names for each
  // PresetRef. Same listing the SliceModal pulls — reused here to avoid a
  // second round-trip to the slicer registry.
  const presetsRequest = createQuery(() => ({
    queryKey: ['slicer-presets'],
    queryFn: () => api.getSlicerPresets(),
  }));
  const { data: presets } = $derived(presetsRequest.current);

  // Printers list for the target picker (PR B).
  const printersRequest = createQuery(() => ({
    queryKey: ['printers'],
    queryFn: () => api.getPrinters(),
  }));
  const { data: printers } = $derived(printersRequest.current);

  const updateMutation = mutation({
    mutationFn: ({
      id,
      name,
      description,
      target_printer_id,
      target_kind,
      target_model_class,
      fanout_strategy,
    }: {
      id: number;
      name?: string;
      description?: string | null;
      target_printer_id?: number | null;
      target_kind?: 'specific_printer' | 'printer_class';
      target_model_class?: string | null;
      fanout_strategy?: 'max_parallel' | 'fill_one_first' | 'round_robin';
    }) =>
      api.updateSlicerPipeline(id, {
        name,
        description,
        target_printer_id,
        target_kind,
        target_model_class,
        fanout_strategy,
      }),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['slicer-pipelines'] });
      showToast($t('settings.pipelines.toast.saved', 'Pipeline saved'), 'success');
    },
    onError: (err: Error) => {
      showToast(err.message || $t('settings.pipelines.toast.saveFailed', 'Save failed'), 'error');
    },
  });

  const deleteMutation = mutation({
    mutationFn: (id: number) => api.deleteSlicerPipeline(id),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['slicer-pipelines'] });
      showToast($t('settings.pipelines.toast.deleted', 'Pipeline deleted'), 'success');
    },
    onError: (err: Error) => {
      showToast(err.message || $t('settings.pipelines.toast.deleteFailed', 'Delete failed'), 'error');
    },
  });

  // Panel-level search + filter (#1425 PR C polish). Filters by pipeline name
  // (case-insensitive substring) and by target — the dropdown lists every
  // distinct target in use across the saved pipelines so operators can jump
  // straight to "show me everything for X1C #2" or "everything for the H2D
  // class". State is local — list is small enough that re-rendering on every
  // keystroke is fine.
  let searchTerm = $state('');

  // Encoded target filter value: '' = all, 'none' = no target set,
  // 'p:<printer_id>' = specific printer, 'c:<model_class>' = printer class.
  let targetFilter = $state<string>('');

  const allPipelines = $derived(list?.pipelines ?? []);

  // Build the dropdown's options from the targets actually in use. Only
  // printers / classes that at least one pipeline points at appear — keeps
  // the dropdown short and meaningful for installs with many printers but
  // few pipelines.
  const targetOptions = $derived.by(() => {
    const printerIds = new Set<number>();
    const classes = new Set<string>();
    let anyWithoutTarget = false;
    for (const p of allPipelines) {
      if (p.target_kind === 'printer_class' && p.target_model_class) {
        classes.add(p.target_model_class);
      } else if (p.target_printer_id) {
        printerIds.add(p.target_printer_id);
      } else {
        anyWithoutTarget = true;
      }
    }
    return {
      printers: (printers ?? []).filter((pr) => printerIds.has(pr.id)),
      classes: Array.from(classes).sort(),
      anyWithoutTarget,
    };
  });

  const pipelines = $derived.by(() => {
    const term = searchTerm.trim().toLowerCase();
    return allPipelines.filter((p) => {
      if (term && !p.name.toLowerCase().includes(term)) return false;
      if (targetFilter === 'none') {
        const hasTarget =
          p.target_kind === 'printer_class' ? !!p.target_model_class : p.target_printer_id !== null;
        if (hasTarget) return false;
      } else if (targetFilter.startsWith('p:')) {
        const wantId = parseInt(targetFilter.slice(2), 10);
        if (p.target_kind === 'printer_class' || p.target_printer_id !== wantId) return false;
      } else if (targetFilter.startsWith('c:')) {
        const wantClass = targetFilter.slice(2);
        if (p.target_kind !== 'printer_class' || p.target_model_class !== wantClass) return false;
      }
      return true;
    });
  });
</script>

<Card>
  <CardHeader>
    <h3 class="text-base font-semibold text-white flex items-center gap-2">
      <Workflow class="w-4 h-4 text-bambu-green" />
      {$t('settings.pipelines.title', 'Slicer Pipelines')}
    </h3>
    <p class="text-xs text-bambu-gray mt-1">
      {$t(
        'settings.pipelines.subtitle',
        'Reusable preset bundles (printer + process + filaments + bed type). Save one from the Slice dialog and apply it with a single click on the next file.',
      )}
    </p>
  </CardHeader>
  <CardContent>
    {#if isLoading}<div class="flex items-center gap-2 text-sm text-bambu-gray">
        <Loader2 class="w-4 h-4 animate-spin" />
        {$t('settings.pipelines.loading', 'Loading pipelines…')}
      </div>{/if}
    {#if error}<div class="text-sm text-red-700 dark:text-red-400">
        {$t('settings.pipelines.loadError', 'Could not load pipelines.')}
      </div>{/if}
    <!-- Search + target-type filter. Only render when there are pipelines
            to filter; the empty-state hint reads better without controls. -->
    {#if !isLoading && !error && allPipelines.length > 0}<div class="flex flex-wrap items-center gap-2 mb-3">
        <div class="relative flex-1 min-w-[12rem]">
          <Search
            class="absolute left-2 top-1/2 -translate-y-1/2 w-3.5 h-3.5 text-bambu-gray pointer-events-none"
          />
          <input
            type="search"
            value={searchTerm}
            oninput={(e) => (searchTerm = e.currentTarget.value)}
            placeholder={$t('settings.pipelines.searchPlaceholder', 'Search pipelines…')}
            aria-label={$t('settings.pipelines.searchPlaceholder', 'Search pipelines…')}
            class="w-full pl-7 pr-2 py-1 text-xs bg-bambu-dark border border-bambu-dark-tertiary rounded text-white"
          />
        </div>
        <select
          value={targetFilter}
          onchange={(e) => (targetFilter = e.currentTarget.value)}
          aria-label={$t('settings.pipelines.filterTarget', 'Filter by target')}
          class="text-xs px-2 py-1 bg-bambu-dark border border-bambu-dark-tertiary rounded text-white"
        >
          <option value="">
            {$t('settings.pipelines.filter.all', 'All targets')}
          </option>
          {#if targetOptions.printers.length > 0}<optgroup
              label={$t('settings.pipelines.field.targetKindSpecific', 'Specific printer')}
            >
              {#each targetOptions.printers as p (`p-${p.id}`)}
                <option value={`p:${p.id}`}>
                  {p.name}
                </option>
              {/each}
            </optgroup>{/if}
          {#if targetOptions.classes.length > 0}<optgroup
              label={$t('settings.pipelines.field.targetKindClass', 'Printer class')}
            >
              {#each targetOptions.classes as c (`c-${c}`)}
                <option value={`c:${c}`}>
                  {$t('library.runWithPipeline.classTarget', 'Any {{model}}', { model: c })}
                </option>
              {/each}
            </optgroup>{/if}
          {#if targetOptions.anyWithoutTarget}<option value="none">
              {$t('settings.pipelines.filter.noTarget', 'No target set')}
            </option>{/if}
        </select>
        {#if searchTerm || targetFilter}<span class="text-xs text-bambu-gray">
            {$t('settings.pipelines.filter.count', '{{shown}} / {{total}}', {
              shown: pipelines.length,
              total: allPipelines.length,
            })}
          </span>{/if}
      </div>{/if}
    {#if !isLoading && !error && allPipelines.length === 0}<div class="text-sm text-bambu-gray space-y-2">
        <p>{$t('settings.pipelines.empty.title', 'No pipelines yet.')}</p>
        <p>
          {$t(
            'settings.pipelines.empty.howto',
            'Open the Slice dialog for any file, pick your printer / process / filaments / bed type, then click "Save as pipeline". Your saved pipelines will appear here.',
          )}
        </p>
      </div>{/if}
    {#if !isLoading && !error && allPipelines.length > 0 && pipelines.length === 0}<p
        class="text-sm text-bambu-gray"
      >
        {$t('settings.pipelines.filter.noMatches', 'No pipelines match the current filters.')}
      </p>{/if}
    {#if !isLoading && !error && pipelines.length > 0}<div class="space-y-2">
        {#each pipelines as p (p.id)}
          <PipelineRow
            pipeline={p}
            {presets}
            printers={printers ?? []}
            onSave={async (payload) => {
              try {
                await updateMutation.mutateAsync({ id: p.id, ...payload });
                return true;
              } catch {
                // The mutation displays the error. Keep this editor open.
                return false;
              }
            }}
            onDelete={() => {
              if (
                confirm(
                  $t('settings.pipelines.confirmDelete', 'Delete this pipeline? This cannot be undone.'),
                )
              ) {
                deleteMutation.mutate(p.id);
              }
            }}
            saving={updateMutation.isPending}
            deleting={deleteMutation.isPending}
          />
        {/each}
      </div>{/if}
  </CardContent>
</Card>
