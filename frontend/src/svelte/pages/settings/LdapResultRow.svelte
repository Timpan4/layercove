<script lang="ts">
  import { CheckCircle2 } from '@lucide/svelte';
  import { type LDAPSearchResult } from '../../../api/client';
  import { t } from '../../i18n';

  interface LdapResultRowProps {
    result: LDAPSearchResult;
    selected: boolean;
    onSelect: () => void;
  }

  let { result, selected, onSelect }: LdapResultRowProps = $props();

  const disabled = $derived(result.already_provisioned);
</script>

<li>
  <button
    type="button"
    onclick={onSelect}
    {disabled}
    class={`w-full text-left px-3 py-2 flex items-center gap-3 transition-colors ${
      disabled
        ? 'opacity-50 cursor-not-allowed'
        : selected
          ? 'bg-bambu-green/10'
          : 'hover:bg-bambu-dark-tertiary'
    }`}
  >
    <div class="flex-1 min-w-0">
      <p class="text-sm text-white truncate">
        <span class="font-medium">{result.username}</span>
        {#if result.display_name}<span class="text-bambu-gray"> — {result.display_name}</span>{/if}
      </p>
      {#if result.email}<p class="text-xs text-bambu-gray truncate">{result.email}</p>{/if}
    </div>
    {#if disabled}<span class="flex items-center gap-1 text-xs text-bambu-gray whitespace-nowrap">
        <CheckCircle2 class="w-3.5 h-3.5" />
        {$t('users.modal.ldapAlreadyProvisioned')}
      </span>{/if}
  </button>
</li>
