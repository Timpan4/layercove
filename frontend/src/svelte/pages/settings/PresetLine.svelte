<script lang="ts">
  import { type PresetRef, type PresetSource } from '../../../api/client';

  const SOURCE_LABEL: Record<PresetSource, string> = {
    orca_cloud: 'Orca Cloud',
    cloud: 'Bambu Cloud',
    local: 'Imported',
    standard: 'Standard',
  };

  let {
    label,
    ref,
    name,
  }: {
    label: string;
    ref: PresetRef;
    name: string | null;
  } = $props();
</script>

<div class="text-bambu-gray truncate">
  <span class="font-medium text-bambu-gray/80">{label}:</span>{' '}
  {#if name}<span class="text-white">{name}</span>{:else}<span class="text-amber-700 dark:text-amber-400">
      [{SOURCE_LABEL[ref.source]} #{ref.id}]
    </span>{/if}
</div>
