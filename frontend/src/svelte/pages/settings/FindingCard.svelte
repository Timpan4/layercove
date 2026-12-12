<script lang="ts">
  import { XCircle, AlertTriangle, ExternalLink, Wrench, ServerCog, Bug } from '@lucide/svelte';
  import { type LogFinding, type LogFindingCategory } from '../../../api/client';
  import { t } from '../../i18n';

  const WIKI_TROUBLESHOOTING = 'https://wiki.bambuddy.cool/reference/troubleshooting/';

  const CATEGORY_META: Record<LogFindingCategory, { icon: typeof XCircle; badgeClass: string }> = {
    layer8: { icon: Wrench, badgeClass: 'bg-bambu-green/15 text-bambu-green border-bambu-green/30' },
    environment: {
      icon: ServerCog,
      badgeClass:
        'bg-amber-100 dark:bg-amber-500/15 text-amber-700 dark:text-amber-300 border-amber-300 dark:border-amber-500/30',
    },
    bug: {
      icon: Bug,
      badgeClass:
        'bg-red-100 dark:bg-red-500/15 text-red-700 dark:text-red-300 border-red-300 dark:border-red-500/30',
    },
  };

  let { finding }: { finding: LogFinding } = $props();

  const id = $derived(finding.signature_id);

  const chamberImage = $derived(/chamber[ -]?image|\b6000\b/i.test(finding.sample));

  const rtsps = $derived(/rtsps?|\b322\b/i.test(finding.sample));

  const cameraPort = $derived(chamberImage ? '6000' : rtsps ? '322' : '322 / 6000');

  const cameraEndpoint = $derived(
    chamberImage ? 'chamber-image 6000' : rtsps ? 'RTSPS 322' : 'RTSPS 322 / chamber-image 6000',
  );

  const name = $derived($t(`systemHealth.signature.${id}.name`, { defaultValue: id }));

  const cause = $derived($t(`systemHealth.signature.${id}.cause`, { defaultValue: '', cameraEndpoint }));

  const fix = $derived($t(`systemHealth.signature.${id}.fix`, { defaultValue: '', cameraPort }));

  const meta = $derived(CATEGORY_META[finding.category] ?? CATEGORY_META.bug);

  const CategoryIcon = $derived(meta.icon);

  const SeverityIcon = $derived(finding.severity === 'error' ? XCircle : AlertTriangle);

  const severityColor = $derived(
    finding.severity === 'error' ? 'text-red-600 dark:text-red-400' : 'text-amber-600 dark:text-amber-400',
  );
</script>

<div class="bg-bambu-dark rounded-lg border border-bambu-dark-tertiary p-4 space-y-2">
  <div class="flex items-start gap-3">
    <SeverityIcon class={`w-5 h-5 flex-shrink-0 mt-0.5 ${severityColor}`} />
    <div class="flex-1 min-w-0">
      <div class="flex items-center gap-2 flex-wrap">
        <span class="text-sm font-medium text-white">{name}</span>
        <span
          class={`inline-flex items-center gap-1 text-xs px-2 py-0.5 rounded-full border ${meta.badgeClass}`}
        >
          <CategoryIcon class="w-3 h-3" />
          {$t(`systemHealth.category.${finding.category}`)}
        </span>
      </div>
      {#if cause}<p class="text-xs text-bambu-gray mt-1">{cause}</p>{/if}
    </div>
  </div>

  {#if fix}<div class="text-xs text-white/90 bg-bambu-dark-secondary rounded px-3 py-2">
      <span class="text-bambu-green font-medium">{$t('systemHealth.fixLabel')}</span>
      {fix}
    </div>{/if}

  <div class="text-xs font-mono text-bambu-gray/70 bg-bambu-dark-secondary rounded px-3 py-2 break-all">
    {finding.sample}
  </div>

  <div class="flex items-center justify-between gap-2 flex-wrap">
    <span class="text-xs text-bambu-gray">
      {$t('systemHealth.occurrences', { times: finding.count, lastSeen: finding.last_seen })}
    </span>
    <a
      href={`${WIKI_TROUBLESHOOTING}#${finding.wiki_anchor}`}
      target="_blank"
      rel="noopener noreferrer"
      class="inline-flex items-center gap-1 text-xs text-bambu-green hover:underline"
    >
      {$t('systemHealth.learnMore')}
      <ExternalLink class="w-3 h-3" />
    </a>
  </div>
</div>
