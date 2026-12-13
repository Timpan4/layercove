<script lang="ts">
  import { onMount } from 'svelte';

  let now = $state(Date.now());
  onMount(() => {
    const clock = setInterval(() => (now = Date.now()), 30_000);
    return () => clearInterval(clock);
  });
  import { type LongLivedCameraToken } from '../../../api/client';
  import TokenRow from './TokenRow.svelte';
  import { t } from '../../i18n';

  interface TokenTableProps {
    tokens: LongLivedCameraToken[];
    showOwner?: boolean;
    userIdToName?: Map<number, string>;
    onRevoke: (id: number) => void;
    emptyMessage: string;
  }

  let { tokens, showOwner, userIdToName, onRevoke, emptyMessage }: TokenTableProps = $props();
</script>

{#if tokens.length === 0}
  <p class="text-sm text-bambu-gray italic">{emptyMessage}</p>
{:else}
  <div class="overflow-x-auto">
    <table class="w-full text-sm">
      <thead class="text-bambu-gray text-left border-b border-bambu-dark-tertiary">
        <tr>
          <th class="py-2 px-3 font-medium">{$t('cameraTokens.list.name', 'Name')}</th>
          {#if showOwner}<th class="py-2 px-3 font-medium">{$t('cameraTokens.list.owner', 'Owner')}</th>{/if}
          <th class="py-2 px-3 font-medium">{$t('cameraTokens.list.prefix', 'Prefix')}</th>
          <th class="py-2 px-3 font-medium">{$t('cameraTokens.list.created', 'Created')}</th>
          <th class="py-2 px-3 font-medium">{$t('cameraTokens.list.expires', 'Expires')}</th>
          <th class="py-2 px-3 font-medium">{$t('cameraTokens.list.lastUsed', 'Last used')}</th>
          <th class="py-2 px-3"></th>
        </tr>
      </thead>
      <tbody>
        {#each tokens as tok (tok.id)}
          <TokenRow {now}
            token={tok}
            {showOwner}
            ownerLabel={userIdToName?.get(tok.user_id) ?? `#${tok.user_id}`}
            {onRevoke}
          />
        {/each}
      </tbody>
    </table>
  </div>
{/if}
