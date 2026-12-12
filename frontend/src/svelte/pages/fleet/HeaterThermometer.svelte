<script lang="ts">
  import { type HeaterThermometerProps } from './PrintersPageData';
  import { inlineStyles } from './dom';

  let { className, color, isHeating }: HeaterThermometerProps = $props();
  const colorMap: Record<string, string> = $derived({
    'text-orange-400': '#fb923c',
    'text-blue-400': '#60a5fa',
    'text-green-400': '#4ade80',
  });
  const fillColor = $derived(colorMap[color] || '#888');
  const glowStyle = $derived(
    isHeating
      ? {
          filter: `drop-shadow(0 0 4px ${fillColor}) drop-shadow(0 0 8px ${fillColor})`,
        }
      : {},
  );
</script>

{#if isHeating}<svg
    class={className}
    style={inlineStyles(glowStyle)}
    viewBox="0 0 12 20"
    fill="none"
    xmlns="http://www.w3.org/2000/svg"
  >
    <rect x="4.5" y="3" width="3" height="9.5" fill={fillColor} rx="0.5" />
    <circle cx="6" cy="15" r="2" fill={fillColor} />
    <path
      d="M6 0.5C4.6 0.5 3.5 1.6 3.5 3V12.1C2.6 12.8 2 13.9 2 15C2 17.2 3.8 19 6 19C8.2 19 10 17.2 10 15C10 13.9 9.4 12.8 8.5 12.1V3C8.5 1.6 7.4 0.5 6 0.5Z"
      stroke={fillColor}
      stroke-width="1"
      fill="none"
    />
  </svg>{:else}<svg class={className} viewBox="0 0 12 20" fill="none" xmlns="http://www.w3.org/2000/svg">
    <path
      d="M6 0.5C4.6 0.5 3.5 1.6 3.5 3V12.1C2.6 12.8 2 13.9 2 15C2 17.2 3.8 19 6 19C8.2 19 10 17.2 10 15C10 13.9 9.4 12.8 8.5 12.1V3C8.5 1.6 7.4 0.5 6 0.5Z"
      stroke={fillColor}
      stroke-width="1"
      fill="none"
    />
    <circle cx="6" cy="15" r="2.5" stroke={fillColor} stroke-width="1" fill="none" />
  </svg>{/if}
