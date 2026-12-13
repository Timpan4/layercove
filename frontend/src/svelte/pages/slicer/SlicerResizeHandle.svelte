<script lang="ts">
  let {
    width,
    onChange,
    inverse = false,
  }: { width: number; onChange: (width: number) => void; inverse?: boolean } = $props();
  let drag: { x: number; width: number } | null = null;
  const clamp = (value: number) => Math.max(320, Math.min(560, value));
  const move = (event: PointerEvent) => {
    if (drag) onChange(clamp(drag.width + (inverse ? drag.x - event.clientX : event.clientX - drag.x)));
  };
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions (Resizable separator supports focus and arrow keys.) -->
<div
  role="separator"
  aria-valuenow={width}
  aria-valuemin={320}
  aria-valuemax={560}
  tabindex={0}
  aria-label="Resize settings sidebar"
  aria-orientation="vertical"
  onpointerdown={(event) => {
    drag = { x: event.clientX, width };
    event.currentTarget.setPointerCapture(event.pointerId);
  }}
  onpointermove={move}
  onlostpointercapture={() => {
    drag = null;
  }}
  onpointerup={(event) => {
    drag = null;
    event.currentTarget.releasePointerCapture(event.pointerId);
  }}
  onkeydown={(event) => {
    if (event.key === 'ArrowLeft' || event.key === 'ArrowRight') {
      const delta = event.key === 'ArrowRight' ? 16 : -16;
      onChange(clamp(width + (inverse ? -delta : delta)));
    }
  }}
  class="group relative z-20 w-1 shrink-0 cursor-col-resize bg-white/10 outline-none focus:bg-bambu-green"
>
  <span class="absolute inset-y-0 -left-1 -right-1 group-hover:bg-bambu-green/30"></span>
</div>
