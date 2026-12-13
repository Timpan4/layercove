<script lang="ts">
  let {
    className,
  }: {
    className?: string;
  } = $props();
</script>

<svg class={className} viewBox="0 0 12 20" fill="none" xmlns="http://www.w3.org/2000/svg">
  <rect x="4.5" y="8" width="3" height="4.5" fill="#d4a017" rx="0.5" />
  <circle cx="6" cy="15" r="2" fill="#d4a017" />
  <path
    d="M6 0.5C4.6 0.5 3.5 1.6 3.5 3V12.1C2.6 12.8 2 13.9 2 15C2 17.2 3.8 19 6 19C8.2 19 10 17.2 10 15C10 13.9 9.4 12.8 8.5 12.1V3C8.5 1.6 7.4 0.5 6 0.5Z"
    stroke="#C3C2C1"
    stroke-width="1"
    fill="none"
  />
</svg>
