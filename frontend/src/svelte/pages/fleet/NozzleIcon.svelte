<script lang="ts">
  let {
    className,
  }: {
    className?: string;
  } = $props();
</script>

<svg
  class={className}
  viewBox="0 0 24 24"
  fill="none"
  xmlns="http://www.w3.org/2000/svg"
  stroke="currentColor"
  stroke-width="1.5"
  stroke-linecap="round"
  stroke-linejoin="round"
>
  <rect x="9.2" y="3.4" width="5.6" height="8.1" />
  <rect x="6" y="11.5" width="12.1" height="3.7" />
  <path d="M 7.3 15.2 L 12.1 19.6 L 16.7 15.2" />
</svg>
