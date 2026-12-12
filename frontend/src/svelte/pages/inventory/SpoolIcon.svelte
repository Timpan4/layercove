<script lang="ts">
  import { styles } from './styles';

  interface SpoolIconProps {
    color: string;
    isEmpty: boolean;
    size?: number;
  }
  let { color, isEmpty, size = 32 }: SpoolIconProps = $props();
</script>

{#if isEmpty}<div
    class="rounded-full border-2 border-dashed border-zinc-500 flex items-center justify-center"
    use:styles={{ width: size, height: size }}
  >
    <div class="w-2 h-2 rounded-full bg-zinc-600"></div>
  </div>{:else}<svg width={size} height={size} viewBox="0 0 32 32">
    <circle cx="16" cy="16" r="14" fill={color} stroke="white" stroke-width="1.5" stroke-opacity="0.7" />

    <circle cx="16" cy="16" r="11" fill={color} use:styles={{ filter: 'brightness(0.85)' }} />
  </svg>{/if}
