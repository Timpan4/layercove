<script lang="ts">
  let { percent, color = 'bg-bambu-green' }: { percent: number; color?: string } = $props();
</script>

<div class="w-full h-2 bg-bambu-dark rounded-full overflow-hidden">
  <div class={`h-full ${color} transition-all duration-300`} style:width={`${Math.min(100, percent)}%`}></div>
</div>
