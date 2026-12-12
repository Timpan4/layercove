<script lang="ts">
  let {
    active,
    onClick,
    label,
    green,
  }: {
    active: boolean;
    onClick: () => void;
    label: string;
    green?: boolean;
  } = $props();
</script>

<button
  aria-pressed={active}
  onclick={onClick}
  class={`px-4 py-1.5 rounded-full text-sm font-medium border whitespace-nowrap shrink-0 transition-colors ${
    active
      ? green
        ? 'bg-bambu-green/20 text-bambu-green border-bambu-green/50'
        : 'bg-white/10 text-white border-white/20'
      : 'bg-transparent text-white/40 border-bambu-dark-tertiary hover:text-white/60'
  }`}
>
  {label}
</button>
