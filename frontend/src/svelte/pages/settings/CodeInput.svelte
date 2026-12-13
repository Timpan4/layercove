<script lang="ts">
  let {
    value,
    onChange,
    placeholder,
    maxLength = 6,
  }: {
    value: string;
    onChange: (v: string) => void;
    placeholder?: string;
    maxLength?: number;
  } = $props();
</script>

<input
  type="text"
  {value}
  oninput={(e) => {
    const field = e.currentTarget;
    field.value = field.value.toUpperCase().replace(/\s/g, '').slice(0, maxLength);
    onChange(field.value);
  }}
  class="w-full px-4 py-3 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:outline-none focus:ring-2 focus:ring-bambu-green/50 focus:border-bambu-green transition-colors font-mono tracking-widest text-center"
  {placeholder}
  autocomplete="one-time-code"
/>
