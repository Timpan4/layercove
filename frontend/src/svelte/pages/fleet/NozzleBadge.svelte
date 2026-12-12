<script lang="ts">
  import { theme } from '../../theme.svelte';
  import { inlineStyles } from './dom';

  let {
    side,
  }: {
    side: 'L' | 'R';
  } = $props();
  const { mode } = $derived(theme);
  const bgColor = $derived(mode === 'dark' ? '#1a4d2e' : '#e7f5e9');
</script>

<span
  class="inline-flex items-center justify-center w-4 h-4 text-[10px] font-bold rounded"
  style={inlineStyles({
    backgroundColor: bgColor,
    color: '#00ae42',
  })}
>
  {side}
</span>
