<script lang="ts">
  let {
    className,
  }: {
    className?: string;
  } = $props();
</script>

<svg
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width="2"
  stroke-linecap="round"
  stroke-linejoin="round"
  class={className}
>
  <rect x="2" y="15" width="5" height="5" rx="0.5" />
  <rect x="9.5" y="15" width="5" height="5" rx="0.5" fill="currentColor" opacity="0.3" />
  <rect x="17" y="15" width="5" height="5" rx="0.5" />

  <path d="M4 12 C4 6, 14 6, 14 12" />
  <polyline points="12,10 14,12 12,14" />
</svg>
