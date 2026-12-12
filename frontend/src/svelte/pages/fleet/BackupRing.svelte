<script lang="ts">
  import { normalizeColor, type BackupGroup } from '../../../utils/amsHelpers';
  import { formatSlotLabel, pickContrastTextColor } from './AmsBackupModalData';
  import { inlineStyles } from './dom';

  let {
    group,
    trayCountByAms,
    innerBg,
    textPrimary,
    textSecondary,
    showExtruderBadge,
    extruderLabel,
  }: {
    group: BackupGroup;
    trayCountByAms: Map<number, number>;
    innerBg: string;
    textPrimary: string;
    textSecondary: string;
    showExtruderBadge: boolean;
    extruderLabel: string;
  } = $props();
  const filamentHex = $derived(normalizeColor(group.trayColor || undefined));
  const ringTextColor = $derived(pickContrastTextColor(group.trayColor));
  const labelPillBg = $derived(ringTextColor === '#FFFFFF' ? 'rgba(0,0,0,0.45)' : 'rgba(255,255,255,0.7)');
  const n = $derived(group.members.length);
  const labelRadius = 76;
</script>

<div class="relative flex flex-col items-center">
  {#if showExtruderBadge}<span
      class="absolute -top-1 -left-1 z-10 w-6 h-6 rounded-full flex items-center justify-center text-xs font-bold shadow"
      style={inlineStyles({
        backgroundColor: textPrimary,
        color: innerBg,
      })}
      aria-label={extruderLabel}
      title={extruderLabel}
    >
      {extruderLabel}
    </span>{/if}
  <svg viewBox="-100 -100 200 200" class="w-44 h-44">
    <circle cx="0" cy="0" r="95" fill="none" stroke={textSecondary} stroke-opacity="0.25" stroke-width="1" />

    <circle cx="0" cy="0" r="92" fill={filamentHex} />

    <circle cx="0" cy="0" r="56" fill={innerBg} />

    <circle cx="0" cy="0" r="56" fill="none" stroke={textSecondary} stroke-opacity="0.3" stroke-width="1" />

    <text
      x="0"
      y="-4"
      text-anchor="middle"
      dominant-baseline="middle"
      font-size="14"
      font-weight="700"
      fill={textPrimary}
    >
      {group.displayName || '—'}
    </text>

    <text
      x="0"
      y="16"
      text-anchor="middle"
      dominant-baseline="middle"
      font-size="11"
      font-weight="500"
      fill={textSecondary}
    >
      {`${n}× ↻`}
    </text>

    {#each group.members as m, i (`${m.amsId}-${m.slotIdx}`)}
      {@const angleDeg = (i * 360) / n - 90}
      {@const rad = (angleDeg * Math.PI) / 180}
      {@const x = labelRadius * Math.cos(rad)}
      {@const y = labelRadius * Math.sin(rad)}
      {@const label = formatSlotLabel(m.amsId, m.slotIdx, trayCountByAms.get(m.amsId) ?? 4)}
      {@const pillWidth = Math.max(22, label.length * 7 + 8)}
      <g>
        <rect
          x={x - pillWidth / 2}
          y={y - 9}
          width={pillWidth}
          height={18}
          rx={9}
          ry={9}
          fill={labelPillBg}
        />
        <text
          {x}
          {y}
          text-anchor="middle"
          dominant-baseline="middle"
          font-size="12"
          font-weight="700"
          fill={ringTextColor}
        >
          {label}
        </text>
      </g>
    {/each}
  </svg>
</div>
