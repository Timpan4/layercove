<script lang="ts">
  import { type SortOption, type PrintersPagePrototypeProps } from './PrintersPagePrototypeData';
  import FilterSelect from './FilterSelect.svelte';

  let props: PrintersPagePrototypeProps = $props();
</script>

<div class="flex flex-wrap items-center gap-2">
  <FilterSelect label="Status" value={props.statusFilter} onChange={props.onStatusFilterChange}>
    <option value="all">All statuses</option>
    <option value="printing">Printing</option>
    <option value="paused">Paused</option>
    <option value="idle">Ready</option>
    <option value="finished">Finished</option>
    <option value="error">Needs attention</option>
    <option value="offline">Offline</option>
  </FilterSelect>
  {#if props.availableLocations.length > 0}<FilterSelect
      label="Location"
      value={props.locationFilter}
      onChange={props.onLocationFilterChange}
    >
      <option value="all">All locations</option>
      {#each props.availableLocations as location (location)}
        <option value={location}>{location}</option>
      {/each}
    </FilterSelect>{/if}
  <FilterSelect
    label="Sort"
    value={props.sortBy}
    onChange={(value) => props.onSortChange(value as SortOption)}
  >
    <option value="name">Name</option>
    <option value="status">Status</option>
    <option value="model">Model</option>
    <option value="location">Location</option>
    <option value="eta">Availability</option>
  </FilterSelect>
  <button
    type="button"
    aria-pressed={props.hideOffline}
    onclick={props.onHideOfflineChange}
    class={`lc-pressable h-10 rounded-xl border px-3 text-sm font-medium ${props.hideOffline ? 'border-bambu-green/50 bg-bambu-green/15 text-bambu-green' : 'border-white/10 bg-bambu-dark-tertiary/25 dark:bg-black/25 text-white'}`}
  >
    {props.hideOffline ? 'Offline hidden' : 'Hide offline'}
  </button>
</div>
