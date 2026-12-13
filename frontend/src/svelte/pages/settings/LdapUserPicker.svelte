<script lang="ts">
  import { Loader2, Search, Plus } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import { type UserResponse } from '../../../api/client';
  import Button from '../../Button.svelte';
  import LdapResultRow from './LdapResultRow.svelte';
  import { t } from '../../i18n';
  import { queryClient, createQuery, createMutation as mutation } from '../inventory/query.svelte';

  interface LdapUserPickerProps {
    onSuccess: (user: UserResponse) => void;
  }

  const SEARCH_DEBOUNCE_MS = 300;

  const MIN_QUERY_LENGTH = 2;

  let { onSuccess }: LdapUserPickerProps = $props();

  let rawQuery = $state('');

  let debouncedQuery = $state('');

  let selectedDn = $state.raw<string | null>(null);

  let errorMessage = $state.raw<string | null>(null);

  // Debounce keystrokes — the search hits the directory and we don't want a
  // request per character. 300ms matches the debounce in other typeaheads in
  // this app (e.g. file manager).
  $effect(() => {
    const trimmed = rawQuery.trim();
    if (trimmed.length < MIN_QUERY_LENGTH) {
      debouncedQuery = '';
      return;
    }
    const id = setTimeout(() => (debouncedQuery = trimmed), SEARCH_DEBOUNCE_MS);
    return () => clearTimeout(id);
  });

  // Reset selection when the query changes so a stale selection from a previous
  // search can't be silently submitted.
  $effect(() => {
    void debouncedQuery;
    selectedDn = null;
    errorMessage = null;
  });

  const searchQueryRequest = createQuery(() => ({
    queryKey: ['ldap-search', debouncedQuery],
    queryFn: () => api.searchLDAPDirectory(debouncedQuery),
    enabled: debouncedQuery.length >= MIN_QUERY_LENGTH,
    staleTime: 30_000,
  }));
  const searchQuery = $derived(searchQueryRequest.current);

  const provisionMutation = mutation({
    mutationFn: (username: string) => api.provisionLDAPUser(username),
    onSuccess: (user) => {
      queryClient.invalidateQueries({ queryKey: ['users'] });
      queryClient.invalidateQueries({ queryKey: ['ldap-search'] });
      onSuccess(user);
    },
    onError: (error: Error) => {
      errorMessage = error.message || $t('users.modal.ldapErrorProvision');
    },
  });

  const resultsCurrent = $derived(rawQuery.trim() === debouncedQuery);
  const selectedResult = $derived(resultsCurrent ? searchQuery.data?.find((r) => r.dn === selectedDn) ?? null : null);

  const isShortQuery = $derived(rawQuery.trim().length > 0 && rawQuery.trim().length < MIN_QUERY_LENGTH);

  const isLoading = $derived(searchQuery.isFetching && debouncedQuery.length >= MIN_QUERY_LENGTH);

  const hasResults = $derived(resultsCurrent && !!searchQuery.data && searchQuery.data.length > 0);

  const showNoResults = $derived(
    !isLoading &&
      !!searchQuery.data &&
      searchQuery.data.length === 0 &&
      debouncedQuery.length >= MIN_QUERY_LENGTH,
  );

  const handleProvision = () => {
    if (!selectedResult || selectedResult.already_provisioned) return;
    errorMessage = null;
    provisionMutation.mutate(selectedResult.username);
  };
</script>

<div class="space-y-4">
  <!-- Search input -->
  <div>
    <label for="settings-ldap-search-label" class="block text-sm font-medium text-white mb-2">
      {$t('users.modal.ldapSearchLabel')}
    </label>
    <div class="relative">
      <Search class="w-4 h-4 text-bambu-gray absolute left-3 top-1/2 -translate-y-1/2" />
      <input
        id="settings-ldap-search-label"
        type="text"
        value={rawQuery}
        oninput={(e) => {
        rawQuery = e.currentTarget.value;
        selectedDn = null;
        errorMessage = null;
      }}
        class="w-full pl-9 pr-4 py-3 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:outline-none focus:ring-2 focus:ring-bambu-green/50 focus:border-bambu-green transition-colors"
        placeholder={$t('users.modal.ldapSearchPlaceholder')}
        autocomplete="off"
      />
    </div>
    {#if isShortQuery}<p class="mt-1 text-xs text-bambu-gray">{$t('users.modal.ldapMinChars')}</p>{/if}
  </div>

  <!-- Results panel -->
  <div
    class="min-h-[8rem] max-h-64 overflow-y-auto bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg"
  >
    {#if isLoading}<div class="flex items-center justify-center py-8 text-bambu-gray">
        <Loader2 class="w-4 h-4 animate-spin mr-2" />
        <span>{$t('users.modal.ldapSearching')}</span>
      </div>{/if}

    {#if showNoResults}<div class="flex items-center justify-center py-8 text-bambu-gray text-sm">
        {$t('users.modal.ldapNoResults')}
      </div>{/if}

    {#if searchQuery.isError}<div class="px-3 py-4 text-sm text-red-700 dark:text-red-400">
        {searchQuery.error instanceof Error ? searchQuery.error.message : $t('users.modal.ldapSearchError')}
      </div>{/if}

    {#if !isLoading && hasResults}<ul class="divide-y divide-bambu-dark-tertiary">
        {#each searchQuery.data! as result (result.dn)}
          <LdapResultRow
            {result}
            selected={selectedDn === result.dn}
            onSelect={() => (selectedDn = result.dn)}
          />
        {/each}
      </ul>{/if}

    {#if !isLoading && !searchQuery.data && !searchQuery.isError}<div
        class="flex items-center justify-center py-8 text-bambu-gray text-sm"
      >
        {$t('users.modal.ldapTypeToSearch')}
      </div>{/if}
  </div>

  <!-- Selected user summary -->
  {#if selectedResult}<div
      class="bg-bambu-dark-secondary/50 border border-bambu-green/20 rounded-lg p-3 space-y-1"
    >
      <p class="text-sm text-white">
        <span class="text-bambu-gray">{$t('users.modal.ldapSelectedLabel')}: </span>
        <span class="font-medium">{selectedResult.username}</span>
        {#if selectedResult.display_name}<span class="text-bambu-gray">
            — {selectedResult.display_name}
          </span>{/if}
      </p>
      {#if selectedResult.email}<p class="text-xs text-bambu-gray">{selectedResult.email}</p>{/if}
      <p class="text-xs text-bambu-gray break-all">{selectedResult.dn}</p>
    </div>{/if}

  <!-- Error from the provision mutation -->
  {#if errorMessage}<div
      class="bg-red-50 dark:bg-red-500/10 border border-red-300 dark:border-red-500/30 rounded-lg p-3"
    >
      <p class="text-sm text-red-700 dark:text-red-400">{errorMessage}</p>
    </div>{/if}

  <!-- Submit button -->
  <div class="flex justify-end">
    <Button
      onclick={handleProvision}
      disabled={!selectedResult || selectedResult.already_provisioned || provisionMutation.isPending}
    >
      {#if provisionMutation.isPending}
        <Loader2 class="w-4 h-4 animate-spin" />
        {$t('users.modal.ldapProvisioning')}
      {:else}
        <Plus class="w-4 h-4" />
        {$t('users.modal.ldapProvision')}
      {/if}
    </Button>
  </div>
</div>
