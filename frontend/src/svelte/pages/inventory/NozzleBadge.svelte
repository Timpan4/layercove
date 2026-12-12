<script lang="ts">
  import { styles } from './styles';

  let { side }: { side: 'L' | 'R' } = $props();
</script>

<span
  class="inline-flex items-center justify-center w-4 h-4 text-[9px] font-bold rounded"
  use:styles={{ backgroundColor: '#1a4d2e', color: '#00ae42' }}
>
  {side}
</span>
