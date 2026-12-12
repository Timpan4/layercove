<script lang="ts">
  import { Copy, CheckSquare, Square, StickyNote } from '@lucide/svelte';
  import { type KProfileCardProps, truncateK, getFlowTypeLabel } from './kProfiles';
  let { profile, onEdit, onCopy, selectionMode, isSelected, onToggleSelect, note }: KProfileCardProps =
    $props();
  const flowType = $derived(getFlowTypeLabel(profile.nozzle_id));
  const diameter = $derived(profile.nozzle_diameter);
  const handleClick = () => {
    if (selectionMode && onToggleSelect) {
      onToggleSelect();
    } else {
      onEdit();
    }
  };
</script>

<div class="flex items-center gap-2">
  {#if selectionMode}
    <button aria-label={profile.name || `#${profile.slot_id}`} aria-pressed={!!isSelected} onclick={onToggleSelect} class="text-bambu-gray hover:text-white transition-colors p-1">
      {#if isSelected}
        <CheckSquare class="w-4 h-4 text-bambu-green" />
      {:else}
        <Square class="w-4 h-4" />
      {/if}
    </button>
  {/if}
  <button
    onclick={handleClick}
    class={`flex-1 text-left px-3 py-2 bg-bambu-dark rounded hover:bg-bambu-dark-tertiary transition-colors ${isSelected ? 'ring-1 ring-bambu-green' : ''}`}
  >
    <div class="flex items-center gap-2">
      <span class="text-bambu-green font-mono text-sm font-bold whitespace-nowrap">
        {truncateK(profile.k_value)}
      </span>
      <span class="text-white text-sm truncate flex-1" title={profile.name}>
        {profile.name || 'Unnamed'}
      </span>
      {#if note}
        <span title="Has note"> <StickyNote class="w-3 h-3 text-yellow-500" /> </span>
      {/if} <span class="text-xs text-bambu-gray whitespace-nowrap"> {flowType} {diameter} </span>
    </div>
    {#if note}
      <div class="text-xs mt-0.5 truncate text-yellow-500/70" title={note}>
        Note: {note.length > 50 ? note.substring(0, 50) + '...' : note}
      </div>
    {/if}
  </button>
  {#if !selectionMode && onCopy}
    <button
      onclick={(e) => {
        e.stopPropagation();
        onCopy();
      }}
      class="text-bambu-gray hover:text-white transition-colors p-1"
      title="Copy profile"
    >
      <Copy class="w-4 h-4" />
    </button>
  {/if}
</div>
