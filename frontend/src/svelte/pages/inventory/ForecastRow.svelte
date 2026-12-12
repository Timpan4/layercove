<script lang="ts">
  import { AlertTriangle, ShoppingCart, Check, BellOff, ChevronDown, ChevronUp } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import { getSwatchStyle } from '../../../utils/colors';
  import LogisticStat from './LogisticStat.svelte';
  import SettingField from './SettingField.svelte';
  import SafetyMarginField from './SafetyMarginField.svelte';
  import { createMutation } from './query.svelte';
  import { styles } from './styles';
  import { untrack } from 'svelte';
  import { t as translations } from '../../i18n';
  import { type SkuForecast, formatDate } from './ForecastPanelTypes';

  let {
    forecast: f,
    globalLeadTime,
    canWrite,
    onSaved,
    onCart,
    showToast,
  }: {
    forecast: SkuForecast;
    globalLeadTime: number;
    canWrite: boolean;
    onSaved: () => void;
    onCart: () => void;
    showToast: (msg: string, type: 'success' | 'error') => void;
  } = $props();
  const t = $derived($translations);
  let expanded = $state.raw(false);
  let editingLead = $state.raw(false);
  let editingMargin = $state.raw(false);
  let leadInput = $state.raw(untrack(() => String(f.settings?.lead_time_days ?? 0)));
  let marginInput = $state.raw(untrack(() => String(f.settings?.safety_margin_value ?? 14)));
  let marginUnit = $state.raw<'days' | 'g'>(untrack(() => f.settings?.safety_margin_unit ?? 'days'));
  // Sync inputs when remote settings change and the field is not actively being edited.
  $effect(() => {
    if (!editingLead) leadInput = String(f.settings?.lead_time_days ?? 0);
  });
  $effect(() => {
    if (!editingMargin) {
      marginInput = String(f.settings?.safety_margin_value ?? 14);
      marginUnit = f.settings?.safety_margin_unit ?? 'days';
    }
  });
  const upsertMutation = createMutation({
    mutationFn: api.upsertSkuSettings,
    onSuccess: () => {
      onSaved();
      showToast(t('forecast.settingsSaved'), 'success');
    },
    onError: () => showToast(t('forecast.failedSaveSettings'), 'error'),
  });
  const snoozed = $derived(f.settings?.alerts_snoozed ?? false);
  const label = $derived(
    [f.group.brand, f.group.material, f.group.subtype, f.group.colorName].filter(Boolean).join(' '),
  );
  // Use getSwatchStyle so a Clear (alpha=00) lead spool renders as a
  // checkerboard rather than collapsing to solid black (#1545).
  const colorStyle = $derived(
    f.group.spools[0]?.rgba ? getSwatchStyle(f.group.spools[0].rgba) : { backgroundColor: '#4B5563' },
  );
  const remainPct = $derived(f.totalLabelG > 0 ? Math.round((f.totalRemainingG / f.totalLabelG) * 100) : 0);
  const daysColor = $derived(
    snoozed
      ? 'text-bambu-gray'
      : f.daysRemaining === null
        ? 'text-bambu-gray'
        : f.stockBreakAlert
          ? 'text-red-700 dark:text-red-400'
          : f.reorderAlert
            ? 'text-yellow-700 dark:text-yellow-400'
            : f.daysRemaining < 30
              ? 'text-yellow-700 dark:text-yellow-400'
              : 'text-green-700 dark:text-green-400',
  );
  function upsert(lead: number, marginVal: number, marginUnitArg: 'days' | 'g', alertsSnoozed = snoozed) {
    upsertMutation.mutate({
      material: f.group.material,
      subtype: f.group.subtype,
      brand: f.group.brand,
      color_name: f.group.colorName,
      lead_time_days: lead,
      safety_margin_value: marginVal,
      safety_margin_unit: marginUnitArg,
      alerts_snoozed: alertsSnoozed,
    });
  }
  function toggleSnooze(e: MouseEvent) {
    e.stopPropagation();
    upsert(
      f.settings?.lead_time_days ?? 0,
      f.settings?.safety_margin_value ?? 14,
      f.settings?.safety_margin_unit ?? 'days',
      !snoozed,
    );
  }
  const rowAlertBorder = $derived(
    snoozed ? '' : f.stockBreakAlert ? 'bg-red-500/5' : f.reorderAlert ? 'bg-yellow-500/5' : '',
  );
  function setLeadInput(value: typeof leadInput) {
    leadInput = value;
  }
  function setMarginInput(value: typeof marginInput) {
    marginInput = value;
  }
</script>

{#snippet tierBadge()}{#if f.rateTier === 'history'}<span
      class="inline-flex items-center gap-1 text-xs px-1.5 py-0.5 rounded bg-bambu-green/15 text-bambu-green"
      ><span class="w-1.5 h-1.5 rounded-full bg-bambu-green"></span>{t('forecast.trend')}</span
    >{:else if f.rateTier === 'delta'}<span
      class="inline-flex items-center gap-1 text-xs px-1.5 py-0.5 rounded bg-blue-100 dark:bg-blue-400/15 text-blue-700 dark:text-blue-400"
      ><span class="w-1.5 h-1.5 rounded-full bg-blue-400"></span>{t('forecast.estimated')}</span
    >{:else}<span
      class="inline-flex items-center gap-1 text-xs px-1.5 py-0.5 rounded bg-bambu-dark-tertiary text-bambu-gray/60"
      ><span class="w-1.5 h-1.5 rounded-full bg-bambu-gray/40"></span>{t('forecast.noData')}</span
    >{/if}{/snippet}

<tr
  class={`border-b border-bambu-dark-tertiary/50 cursor-pointer hover:bg-bambu-dark-tertiary/30 transition-colors ${rowAlertBorder} ${snoozed ? 'opacity-50' : ''}`}
  onclick={() => (expanded = !expanded)}
>
  <td class="px-4 py-3">
    <span class="block w-5 h-5 rounded-full border border-black/20" use:styles={colorStyle}></span>
  </td>

  <td class="px-4 py-3">
    <span class="text-sm text-white">{label}</span>
  </td>

  <td class="px-4 py-3">
    <span class="text-sm text-bambu-gray">{f.totalSpools}</span>
  </td>

  <td class="px-4 py-3 min-w-[140px]">
    <div class="flex items-center gap-2">
      <div class="flex-1 h-2 bg-bambu-dark-tertiary rounded-full overflow-hidden">
        <div
          class={`h-full rounded-full ${remainPct > 50 ? 'bg-bambu-green' : remainPct > 20 ? 'bg-yellow-500' : 'bg-red-500'}`}
          use:styles={{ width: `${Math.min(remainPct, 100)}%` }}
        ></div>
      </div>
      <span class="text-xs text-bambu-gray min-w-[40px] text-right">{Math.round(f.totalRemainingG)}g</span>
    </div>
  </td>

  <td class="px-4 py-3">
    <div class="flex items-center gap-1.5 flex-wrap">
      <span class="text-sm text-white">{f.dailyRateG !== null ? `${f.dailyRateG.toFixed(1)}g/d` : '—'}</span>
      {@render tierBadge()}
    </div>
  </td>

  <td class="px-4 py-3">
    <span class={`text-sm font-semibold ${daysColor}`}>
      {#if f.daysRemaining !== null}{`${f.daysRemaining}d`}{:else}<span class="text-bambu-gray font-normal"
          >—</span
        >{/if}
    </span>
  </td>

  <td class="px-4 py-3">
    <span class="text-sm text-bambu-gray">
      {f.projectedEmptyDate ? formatDate(f.projectedEmptyDate) : '—'}
    </span>
  </td>

  <td class="px-4 py-3">
    <span
      class={`text-sm ${!snoozed && f.reorderAlert ? 'text-yellow-700 dark:text-yellow-400' : 'text-bambu-gray'}`}
    >
      {f.reorderTriggerDate ? formatDate(f.reorderTriggerDate) : '—'}
    </span>
  </td>

  <td class="px-4 py-3" onclick={(e) => e.stopPropagation()}>
    <div class="flex items-center justify-end gap-1">
      {#if canWrite}<button
          onclick={onCart}
          class="p-1.5 text-bambu-gray hover:text-bambu-green rounded transition-colors"
          title={t('forecast.addToCart')}
        >
          <ShoppingCart class="w-4 h-4" />
        </button>{/if}
      {#if !snoozed}{#if f.stockBreakAlert}<AlertTriangle
            class="w-4 h-4 text-red-600 dark:text-red-400"
            aria-label={t('forecast.stockBreakRisk')}
          />{:else if f.reorderAlert}<AlertTriangle
            class="w-4 h-4 text-yellow-600 dark:text-yellow-400"
            aria-label={t('forecast.reorderNow')}
          />{:else if f.daysRemaining !== null}<Check class="w-4 h-4 text-bambu-green/50" />{/if}{/if}
      {#if canWrite}<button
          onclick={toggleSnooze}
          class={`p-1 rounded transition-colors ${snoozed ? 'text-amber-600/80 dark:text-amber-400/80 hover:text-amber-700 dark:hover:text-amber-300' : 'text-slate-400 hover:text-white'}`}
          title={t(snoozed ? 'forecast.alertsEnabled' : 'forecast.alertsSnoozed')}
        >
          <BellOff class="w-3.5 h-3.5" />
        </button>{/if}
      <button
        onclick={(e) => {
          e.stopPropagation();
          expanded = !expanded;
        }}
        class="p-1.5 text-bambu-gray hover:text-white rounded transition-colors"
      >
        {#if expanded}<ChevronUp class="w-4 h-4" />{:else}<ChevronDown class="w-4 h-4" />{/if}
      </button>
    </div>
  </td>
</tr>

{#if expanded}<tr class="bg-bambu-dark-tertiary/10">
    <td colspan={9} class="px-6 py-4">
      <div class="space-y-3">
        <div class={`grid gap-2 ${canWrite ? 'grid-cols-2 sm:grid-cols-4' : 'grid-cols-2'}`}>
          <LogisticStat
            label={t('forecast.effectiveLeadTime')}
            value={`${f.effectiveLeadTimeDays}d`}
            hint={t('forecast.effectiveLeadTimeHint', {
              global: globalLeadTime,
              sku: f.settings?.lead_time_days ?? 0,
            })}
          />
          <LogisticStat
            label={t('forecast.reorderPoint')}
            value={`${Math.round(f.reorderPointG)}g`}
            hint={t('forecast.reorderPointHint')}
          />
          {#if canWrite}
            <SettingField
              label={t('forecast.skuLeadTimeOverride')}
              hint={t('forecast.skuLeadTimeHint')}
              unit={t('forecast.leadTime')}
              editing={editingLead}
              value={f.settings?.lead_time_days ?? 0}
              inputValue={leadInput}
              onInputChange={setLeadInput}
              onEdit={() => {
                leadInput = String(f.settings?.lead_time_days ?? 0);
                editingLead = true;
              }}
              onSave={() => {
                const v = parseInt(leadInput, 10);
                if (!isNaN(v) && v >= 0) {
                  upsert(v, f.settings?.safety_margin_value ?? 14, f.settings?.safety_margin_unit ?? 'days');
                  editingLead = false;
                }
              }}
              onCancel={() => (editingLead = false)}
              isPending={upsertMutation.isPending}
              saveLabel={t('forecast.save')}
              cancelLabel={t('forecast.cancel')}
            />
            <SafetyMarginField
              value={f.settings?.safety_margin_value ?? 14}
              unit={marginUnit}
              editing={editingMargin}
              inputValue={marginInput}
              dailyRateG={f.dailyRateG}
              onInputChange={setMarginInput}
              onUnitChange={(u) => (marginUnit = u)}
              onEdit={() => {
                marginInput = String(f.settings?.safety_margin_value ?? 14);
                marginUnit = f.settings?.safety_margin_unit ?? 'days';
                editingMargin = true;
              }}
              onSave={() => {
                const v = parseInt(marginInput, 10);
                if (!isNaN(v) && v >= 0) {
                  upsert(f.settings?.lead_time_days ?? 0, v, marginUnit);
                  editingMargin = false;
                }
              }}
              onCancel={() => (editingMargin = false)}
              isPending={upsertMutation.isPending}
              saveLabel={t('forecast.save')}
              cancelLabel={t('forecast.cancel')}
              safetyMarginLabel={t('forecast.safetyMarginLabel')}
            />
          {/if}
        </div>

        {#if f.group.spools.length > 1}<div class="border-t border-bambu-dark-tertiary pt-3">
            <p class="text-xs text-bambu-gray mb-2">{t('forecast.individualSpools')}</p>
            <div class="bg-bambu-dark-secondary rounded-lg overflow-hidden border border-bambu-dark-tertiary">
              <table class="w-full">
                <thead>
                  <tr class="border-b border-bambu-dark-tertiary bg-bambu-dark-tertiary/30">
                    <th
                      class="px-4 py-3 text-left text-xs font-medium text-bambu-gray uppercase tracking-wide"
                      >#</th
                    >
                    <th
                      class="px-4 py-3 text-left text-xs font-medium text-bambu-gray uppercase tracking-wide"
                      >{t('inventory.remaining')}</th
                    >
                    <th
                      class="px-4 py-3 text-left text-xs font-medium text-bambu-gray uppercase tracking-wide"
                      >{t('inventory.used')}</th
                    >
                    <th
                      class="px-4 py-3 text-left text-xs font-medium text-bambu-gray uppercase tracking-wide"
                      >{t('forecast.labelWeight')}</th
                    >
                  </tr>
                </thead>
                <tbody class="divide-y divide-bambu-dark-tertiary">
                  {#each f.group.spools as s}
                    {@const remaining = Math.max(0, s.label_weight - s.weight_used)}
                    {@const pct = s.label_weight > 0 ? (remaining / s.label_weight) * 100 : 0}
                    <tr class="hover:bg-bambu-dark-tertiary/30 transition-colors">
                      <td class="px-4 py-2">
                        <span class="text-xs font-mono text-bambu-gray/70">#{s.id}</span>
                      </td>
                      <td class="px-4 py-2">
                        <div class="flex items-center gap-3">
                          <div
                            class="w-24 h-1.5 bg-bambu-dark-tertiary rounded-full overflow-hidden flex-shrink-0"
                          >
                            <div
                              class={`h-full rounded-full ${pct > 50 ? 'bg-bambu-green' : pct > 20 ? 'bg-yellow-500' : 'bg-red-500'}`}
                              use:styles={{ width: `${Math.min(pct, 100)}%` }}
                            ></div>
                          </div>
                          <span class="text-sm text-white">{Math.round(remaining)}g</span>
                        </div>
                      </td>
                      <td class="px-4 py-2">
                        <span class="text-sm text-bambu-gray"
                          >{Math.round(Math.max(0, s.weight_used - (s.weight_used_baseline ?? 0)))}g</span
                        >
                      </td>
                      <td class="px-4 py-2">
                        <span class="text-sm text-bambu-gray">{s.label_weight}g</span>
                      </td>
                    </tr>
                  {/each}
                </tbody>
              </table>
            </div>
          </div>{/if}
      </div>
    </td>
  </tr>{/if}
