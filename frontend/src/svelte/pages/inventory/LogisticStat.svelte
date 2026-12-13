<script lang="ts">
  let { label, value, hint }: { label: string; value: string; hint: string } = $props();
</script>

<div class="bg-bambu-dark-tertiary/40 rounded-lg p-3" title={hint}>
  <div class="text-xs font-medium text-white mb-1">{label}</div>
  <div class="text-lg font-semibold text-white">{value}</div>
</div>
