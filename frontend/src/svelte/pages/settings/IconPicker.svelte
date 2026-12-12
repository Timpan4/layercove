<script lang="ts">
  import { AVAILABLE_ICONS, getIconByName } from './icons';

  interface IconPickerProps {
    value: string;
    onChange: (value: string) => void;
  }

  let { value, onChange }: IconPickerProps = $props();

  let isOpen = $state(false);

  const SelectedIcon = $derived(getIconByName(value));
</script>

<div class="relative">
  <button
    type="button"
    onclick={() => (isOpen = !isOpen)}
    class="flex items-center gap-2 px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white hover:border-bambu-gray focus:border-bambu-green focus:outline-none w-full"
  >
    <SelectedIcon class="w-5 h-5" />
    <span class="text-sm text-bambu-gray flex-1 text-left">{value}</span>
  </button>

  {#if isOpen}
    <!-- Backdrop -->
    <div role="presentation" class="fixed inset-0 z-40" onclick={() => (isOpen = false)}></div>

    <!-- Dropdown -->
    <div
      class="absolute z-50 mt-1 w-full max-h-64 overflow-y-auto bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg shadow-lg"
    >
      <div class="grid grid-cols-5 gap-1 p-2">
        {#each AVAILABLE_ICONS as { name, icon: Icon } (name)}
          <button
            type="button"
            onclick={() => {
              onChange(name);
              isOpen = false;
            }}
            class={`p-2 rounded-lg transition-colors flex items-center justify-center ${
              value === name
                ? 'bg-bambu-green text-white'
                : 'hover:bg-bambu-dark-tertiary text-bambu-gray hover:text-white'
            }`}
            title={name}
          >
            <Icon class="w-5 h-5" />
          </button>
        {/each}
      </div>
    </div>
  {/if}
</div>
