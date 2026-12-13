<script lang="ts">
  import { type ConnectFlowProps } from './connections';
  import PickerCard from './PickerCard.svelte';
  import PasteCard from './PasteCard.svelte';
  import PasswordCard from './PasswordCard.svelte';
  let props: ConnectFlowProps = $props();
</script>

{#if props.mode === 'paste' && props.authUrl}
  <PasteCard {...props} authUrl={props.authUrl} />
{:else}
  {#if props.mode === 'password'}
    <PasswordCard {...props} />
  {:else}
    <PickerCard {...props} />
  {/if}
{/if}
