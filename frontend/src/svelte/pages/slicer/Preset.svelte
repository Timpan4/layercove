<script lang="ts">
  let {
    label,
    value,
    options,
    onChange,
  }: { label: string; value: string; options: string[]; onChange: (value: string) => void } = $props();
</script>

<label class="block text-[10px] uppercase tracking-wide text-bambu-gray">
  {label}<select
    {value}
    onchange={(event) => onChange(event.currentTarget.value)}
    class="mt-1 min-h-9 w-full rounded-sm border border-white/10 bg-[#303136] px-2 text-xs normal-case tracking-normal text-white outline-none focus:border-bambu-green"
  >
    {#each [value, ...options].filter((item, index, all) => item && all.indexOf(item) === index) as item (item)}
      <option>{item}</option>
    {/each}
  </select>
</label>
