<script lang="ts">
  import { type SlicerSetting } from './sidebar';
  let {
    field,
    unitId,
    onChange,
    className,
  }: { field: SlicerSetting; unitId?: string; onChange: (value: string) => void; className: string } = $props();
  let inputRef = $state<HTMLInputElement>();
  $effect(() => {
    const input = inputRef;
    const value = field.value;
    if (input && document.activeElement !== input) input.value = value;
  });
</script>

<input
  bind:this={inputRef}
  type="number"
  aria-describedby={unitId}
  step="any"
  min={field.min}
  max={field.max}
  oninput={(event) => {
    if (event.currentTarget.value !== '' && Number.isFinite(event.currentTarget.valueAsNumber))
      onChange(event.currentTarget.value);
  }}
  onblur={(event) => {
    event.currentTarget.value = field.value;
  }}
  class={className}
/>
