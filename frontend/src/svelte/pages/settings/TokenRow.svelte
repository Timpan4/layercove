<script lang="ts">
  import { Trash2 } from '@lucide/svelte';
  import { type LongLivedCameraToken } from '../../../api/client';
  import { parseUTCDate } from '../../../utils/date';
  import { t } from '../../i18n';

  function formatDate(iso: string | null): string {
    if (!iso) return '—';
    const d = parseUTCDate(iso);
    return d ? d.toLocaleString() : '—';
  }

  function isExpired(iso: string, now: number): boolean {
    const d = parseUTCDate(iso);
    return d ? d.getTime() <= now : false;
  }

  interface TokenRowProps {
    now: number;
    token: LongLivedCameraToken;
    showOwner?: boolean;
    ownerLabel?: string;
    onRevoke: (id: number) => void;
  }

  let { now, token, showOwner, ownerLabel, onRevoke }: TokenRowProps = $props();

  const expired = $derived(isExpired(token.expires_at, now));
</script>

<tr class="border-b border-bambu-dark-tertiary last:border-b-0">
  <td class="py-3 px-3 text-white">{token.name}</td>
  {#if showOwner}<td class="py-3 px-3 text-bambu-gray">{ownerLabel}</td>{/if}
  <td class="py-3 px-3 text-bambu-gray font-mono text-xs">{token.lookup_prefix}…</td>
  <td class="py-3 px-3 text-bambu-gray">{formatDate(token.created_at)}</td>
  <td class={`py-3 px-3 ${expired ? 'text-red-700 dark:text-red-400' : 'text-bambu-gray'}`}>
    {formatDate(token.expires_at)}
    {#if expired}<span
        class="ml-2 px-2 py-0.5 text-xs bg-red-100 dark:bg-red-500/20 text-red-700 dark:text-red-300 rounded"
      >
        {$t('cameraTokens.list.expired', 'Expired')}
      </span>{/if}
  </td>
  <td class="py-3 px-3 text-bambu-gray">{formatDate(token.last_used_at)}</td>
  <td class="py-3 px-3 text-right">
    <button
      type="button"
      onclick={() => onRevoke(token.id)}
      class="inline-flex items-center gap-1 px-2 py-1 text-sm text-red-700 dark:text-red-400 hover:text-red-900 dark:hover:text-red-300"
      title={$t('cameraTokens.list.revoke', 'Revoke')}
    >
      <Trash2 class="w-4 h-4" />
      {$t('cameraTokens.list.revoke', 'Revoke')}
    </button>
  </td>
</tr>
