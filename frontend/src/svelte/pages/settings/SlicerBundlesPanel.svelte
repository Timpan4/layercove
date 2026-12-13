<script lang="ts">
  import { Package } from '@lucide/svelte';
  import Card from './Card.svelte';
  import CardContent from './CardContent.svelte';
  import CardHeader from './CardHeader.svelte';
  import { t } from '../../i18n';
</script>

<Card>
  <CardHeader>
    <h3 class="text-base font-semibold text-white flex items-center gap-2">
      <Package class="w-4 h-4 text-bambu-gray" />
      {$t('settings.slicerBundlesRemoved.title', {
        defaultValue: 'Slicer Bundles (removed)',
      })}
    </h3>
  </CardHeader>
  <CardContent className="space-y-2">
    <p class="text-sm text-bambu-gray">
      {$t('settings.slicerBundlesRemoved.description', {
        defaultValue:
          "Printer Preset Bundle (.bbscfg) import was removed. BambuStudio's bundle export only includes user-customised presets, so the import never delivered standard processes / filaments and slicing fell back to embedded settings.",
      })}
    </p>
    <p class="text-sm text-bambu-gray">
      {$t('settings.slicerBundlesRemoved.alternatives', {
        defaultValue:
          'Use Single Preset Import for individual customs, or sync via Bambu Cloud / Orca Cloud. Stock presets come from the slicer sidecar automatically.',
      })}
    </p>
    <p class="text-sm text-bambu-gray">
      {$t('settings.slicerBundlesRemoved.lookupOrder', {
        defaultValue:
          'Slice-time preset lookup order: 1) Imported (local), 2) Orca Cloud, 3) Bambu Cloud, 4) Standard (sidecar fallback).',
      })}
    </p>
  </CardContent>
</Card>
