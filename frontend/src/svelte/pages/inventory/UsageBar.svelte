<script lang="ts">
  import { styles } from './styles';

  let { percent, color }: { percent: number; color: string } = $props();
</script>

<div class="w-full h-2 bg-zinc-700 rounded-full overflow-hidden">
  <div
    class={`h-full rounded-full transition-all ${color}`}
    use:styles={{ width: `${Math.min(100, Math.max(0, percent))}%` }}
  ></div>
</div>
