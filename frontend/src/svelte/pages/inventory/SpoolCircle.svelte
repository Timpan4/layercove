<script lang="ts">
  import { styles } from './styles';

  let { color, size = 56 }: { color: string; size?: number } = $props();
</script>

<svg width={size} height={size} viewBox="0 0 56 56">
  <circle cx="28" cy="28" r="26" fill={color} />
  <circle cx="28" cy="28" r="20" fill={color} use:styles={{ filter: 'brightness(0.85)' }} />
  <ellipse cx="20" cy="20" rx="6" ry="4" fill="white" opacity="0.3" />
  <circle cx="28" cy="28" r="8" fill="#2d2d2d" />
  <circle cx="28" cy="28" r="5" fill="#1a1a1a" />
</svg>
