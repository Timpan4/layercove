<script lang="ts">
  import {
    api,
    type Printer,
    type SlicerCatalogAccount,
    type SlicerCatalogProfile,
  } from '../../../api/client';
  import { t } from '../../i18n';
  import { auth, hasPermission } from '../../auth.svelte';
  import { createQuery, createMutation, queryClient } from '../inventory/query.svelte';
  import { disabledTitle, PROFILE_PAGE_SIZE } from './catalog';
  import Button from '../../Button.svelte';
  import Card from './Card.svelte';
  import CardContent from './CardContent.svelte';
  import ProfileRow from './ProfileRow.svelte';
  import Collapsible from './Collapsible.svelte';
  const authEnabled = $derived(auth.authEnabled);
  const canUpdate = $derived(!authEnabled || hasPermission('settings:update'));
  const canCloud = $derived(!authEnabled || hasPermission('cloud:auth'));
  const canOrca = $derived(!authEnabled || hasPermission('orca_cloud:auth'));
  let consentAccount = $state<SlicerCatalogAccount | null>(null);
  let retireProfile = $state<SlicerCatalogProfile | null>(null);
  let consentChecked = $state(false);
  let selectedAccount = $state<number>();
  let selectedRevisions = $state<Record<number, number[]>>({});
  let profileId = $state('');
  let printerId = $state('');
  let profileOffset = $state(0);
  let profileSearch = $state('');
  let revisionProfileId = $state<number>();
  const profileQuery = $derived(profileSearch.trim());
  const profilesObserver = createQuery(() => ({
    queryKey: ['slicerCatalogProfiles', 'management', profileQuery, profileOffset],
    queryFn: () =>
      api.listSlicerCatalogProfiles({
        includeInactive: true,
        limit: PROFILE_PAGE_SIZE + 1,
        offset: profileOffset,
        ...(profileQuery ? { search: profileQuery } : {}),
      }),
  }));
  const profiles = $derived(profilesObserver.current);
  const visibleProfiles = $derived((profiles.data ?? []).slice(0, PROFILE_PAGE_SIZE));
  const hasNextProfilePage = $derived((profiles.data?.length ?? 0) > PROFILE_PAGE_SIZE);
  const mappingProfilesObserver = createQuery(() => ({
    queryKey: ['slicerCatalogProfiles', 'mapping'],
    queryFn: () => api.listSlicerCatalogProfiles({ includeInactive: true }),
  }));
  const mappingProfiles = $derived(mappingProfilesObserver.current);
  const accountsObserver = createQuery(() => ({
    queryKey: ['slicerCatalogAccounts'],
    queryFn: api.listSlicerCatalogAccounts,
  }));
  const accounts = $derived(accountsObserver.current);
  const printersObserver = createQuery<Printer[]>(() => ({
    queryKey: ['printers'],
    queryFn: api.getPrinters,
  }));
  const printers = $derived(printersObserver.current);
  const profilesById = $derived(
    new Map((mappingProfiles.data ?? []).map((profile) => [profile.profile_id, profile])),
  );
  const printersById = $derived(new Map((printers.data ?? []).map((printer) => [printer.id, printer])));
  const mappingsObserver = createQuery(() => ({
    queryKey: ['slicerCatalogMappings'],
    queryFn: api.listSlicerCompatibilityMappings,
  }));
  const mappings = $derived(mappingsObserver.current);
  const reviewsObserver = createQuery(() => ({
    queryKey: ['slicerCatalogReviews', selectedAccount],
    queryFn: () => api.listSlicerCatalogReviews(selectedAccount!),
    enabled: selectedAccount !== undefined,
  }));
  const reviews = $derived(reviewsObserver.current);
  $effect(() => {
    if (selectedAccount === undefined && accounts.data?.[0]) selectedAccount = accounts.data[0].id;
  });
  const refresh = () => {
    queryClient.invalidateQueries({ queryKey: ['slicerCatalog'] });
    queryClient.invalidateQueries({ queryKey: ['slicerCatalogProfiles'] });
    queryClient.invalidateQueries({ queryKey: ['slicerCatalogProfileRevisions'] });
    queryClient.invalidateQueries({ queryKey: ['slicerCatalogAccounts'] });
    queryClient.invalidateQueries({ queryKey: ['slicerCatalogMappings'] });
    if (selectedAccount !== undefined)
      queryClient.invalidateQueries({ queryKey: ['slicerCatalogReviews', selectedAccount] });
  };
  const sync = createMutation({ mutationFn: api.syncStandardCatalog, onSuccess: refresh });
  const syncCloud = createMutation({ mutationFn: api.syncCloudCatalog, onSuccess: refresh });
  const syncOrca = createMutation({ mutationFn: api.syncOrcaCatalog, onSuccess: refresh });
  const share = createMutation({
    mutationFn: (id: number) => api.setSlicerCatalogSharing(id, true),
    onSuccess: () => {
      consentAccount = null;
      consentChecked = false;
      refresh();
    },
  });
  const unshare = createMutation({
    mutationFn: (accountId: number) => api.setSlicerCatalogSharing(accountId, false),
    onSuccess: refresh,
  });
  const review = createMutation({
    mutationFn: ({ id, approved, revisionIds }: { id: number; approved: boolean; revisionIds?: number[] }) =>
      api.reviewSlicerCatalogBatch(id, approved, revisionIds),
    onSuccess: refresh,
  });
  const lifecycle = createMutation({
    mutationFn: ({
      profile,
      revision,
      rollback,
    }: {
      profile: number;
      revision: number;
      rollback?: boolean;
    }) =>
      rollback
        ? api.rollbackSlicerCatalogRevision(profile, revision)
        : api.activateSlicerCatalogRevision(profile, revision),
    onSuccess: refresh,
  });
  const retire = createMutation({
    mutationFn: (profile: SlicerCatalogProfile) =>
      api.retireSlicerCatalogProfile(profile.profile_id, { disableReferences: true }),
    onSuccess: () => {
      retireProfile = null;
      refresh();
    },
  });
  const freeze = createMutation({
    mutationFn: (id: number) => api.freezeSlicerCatalogAccount(id),
    onSuccess: refresh,
  });
  const resume = createMutation({
    mutationFn: (id: number) => api.resumeSlicerCatalogAccount(id),
    onSuccess: refresh,
  });
  const createMapping = createMutation({
    mutationFn: () => api.createSlicerCompatibilityMapping(Number(profileId), Number(printerId)),
    onSuccess: () => {
      profileId = '';
      refresh();
    },
  });
  const deleteMapping = createMutation({
    mutationFn: (id: number) => api.deleteSlicerCompatibilityMapping(id),
    onSuccess: refresh,
  });
  const updateTitle = $derived(canUpdate ? undefined : disabledTitle);
  const canShareAccount = (account: SlicerCatalogAccount) =>
    account.source === 'orca_cloud' ? canOrca : account.source === 'cloud' ? canCloud : false;
</script>

{#snippet syncButton(label: string, mutation: typeof sync, enabled: boolean)}
  <Button
    size="sm"
    variant="secondary"
    onclick={() => mutation.mutate()}
    disabled={!enabled || mutation.isPending}
    title={!enabled ? 'Requires cloud authentication permission' : undefined}
  >
    {label}
  </Button>
{/snippet}
<div class="space-y-6" aria-label="Shared Profiles catalog administration">
  <Card>
    <CardContent>
      <Collapsible defaultOpen>
        {#snippet summary()}
          <h2 class="text-lg font-semibold text-white">Shared Profiles catalog</h2>
        {/snippet}
        <div class="flex flex-wrap items-center justify-between gap-3 mb-4">
          <p class="text-sm text-bambu-gray">Accounts, health, revisions, and compatibility.</p>
          <div class="flex gap-2">
            {@render syncButton('Sync standard', sync, canUpdate)}{@render syncButton(
              'Sync cloud',
              syncCloud,
              canCloud,
            )}{@render syncButton('Sync Orca', syncOrca, canOrca)}
          </div>
        </div>
        <div class="space-y-3">
          {#each accounts.data || [] as account (account.id)}
            {#if unshare.error && unshare.variables === account.id}
              <p role="alert">{unshare.error.message}</p>
            {/if}
            <div class="rounded-lg border border-bambu-dark-tertiary p-3">
              <div class="flex flex-wrap items-center gap-2">
                <strong class="text-white">{account.display_name || account.remote_account_id}</strong><span
                  class="text-xs text-bambu-gray"
                >
                  {account.source} · {account.sharing_state}
                </span><span
                  class={`text-xs ${account.last_sync_error ? 'text-red-400' : 'text-bambu-gray'}`}
                >
                  {account.last_sync_error ||
                    (account.last_successful_sync_at
                      ? `healthy · ${account.last_successful_sync_at}`
                      : 'not synced')}
                </span><span class="text-xs text-bambu-gray">
                  {#if account.sync_frozen}{'frozen'}
                  {/if}
                </span><span class="ml-auto flex gap-2">
                  <label class="flex items-center gap-1 text-sm text-bambu-gray">
                    <input
                      type="checkbox"
                      checked={account.sharing_state === 'shared'}
                      disabled={!canShareAccount(account) || share.isPending || unshare.isPending}
                      onchange={(event) => {
                        event.currentTarget.checked = account.sharing_state === 'shared';
                        selectedAccount = account.id;
                        if (account.sharing_state === 'shared') {
                          unshare.mutate(account.id);
                        } else {
                          consentAccount = account;
                          consentChecked = false;
                        }
                      }}
                    /> Share
                    {#if (share.isPending && share.variables === account.id) || (unshare.isPending && unshare.variables === account.id)}
                      <span role="status">{$t('common.loading')}</span>
                    {/if}
                  </label><Button
                    size="sm"
                    variant="secondary"
                    disabled={!canUpdate}
                    title={updateTitle}
                    onclick={() => {
                      selectedAccount = account.id;
                      (account.sync_frozen ? resume : freeze).mutate(account.id);
                    }}
                  >
                    {account.sync_frozen ? 'Resume' : 'Freeze'}
                  </Button>
                </span>
              </div>
              <p class="mt-2 text-xs text-bambu-gray">
                Consent: {account.consent_at || 'none'} · Cursor: {account.sync_cursor || 'none'}
              </p>
            </div>
          {/each}
        </div>
      </Collapsible>
    </CardContent>
  </Card>
  <Card>
    <CardContent>
      <Collapsible defaultOpen>
        {#snippet summary()}
          <h3 class="text-base font-semibold text-white">Catalog profiles</h3>
        {/snippet}
        <div class="mb-3 flex flex-wrap items-end gap-2">
          <label class="min-w-0 flex-1 text-sm text-bambu-gray">
            {$t('slicerCatalog.searchProfiles')}
            <input
              type="search"
              value={profileSearch}
              oninput={(event) => {
                profileSearch = event.currentTarget.value;
                profileOffset = 0;
              }}
              class="mt-1 w-full rounded border border-bambu-dark-tertiary bg-bambu-dark px-3 py-2 text-white"
            />
          </label>
          {#if profileSearch}
            <Button
              size="sm"
              variant="secondary"
              onclick={() => {
                profileSearch = '';
                profileOffset = 0;
              }}
            >
              {$t('slicerCatalog.clearSearch')}
            </Button>
          {/if}
        </div>
        {#if profiles.isSuccess && profileQuery && visibleProfiles.length === 0}
          <p role="status" class="mb-3 text-sm text-bambu-gray">{$t('slicerCatalog.noSearchMatches')}</p>
        {/if}
        <div class="space-y-2">
          {#each visibleProfiles as profile (profile.profile_id)}
            <ProfileRow
              {profile}
              revisionsOpen={revisionProfileId === profile.profile_id}
              onToggleRevisions={(open) => (revisionProfileId = open ? profile.profile_id : undefined)}
              {canUpdate}
              {updateTitle}
              onLifecycle={(revision, rollback) =>
                lifecycle.mutate({ profile: profile.profile_id, revision, rollback })}
              onRetire={() => {
                retire.reset();
                retireProfile = profile;
              }}
            />
          {/each}
        </div>
        {#if profileOffset > 0 || hasNextProfilePage}
          <div class="mt-4 flex items-center justify-between gap-3">
            <Button
              size="sm"
              variant="secondary"
              disabled={profileOffset === 0}
              onclick={() => (profileOffset = Math.max(0, profileOffset - PROFILE_PAGE_SIZE))}
            >
              Previous
            </Button><span class="text-sm text-bambu-gray">
              Page {Math.floor(profileOffset / PROFILE_PAGE_SIZE) + 1}
            </span><Button
              size="sm"
              variant="secondary"
              disabled={!hasNextProfilePage}
              onclick={() => (profileOffset = profileOffset + PROFILE_PAGE_SIZE)}
            >
              Next
            </Button>
          </div>
        {/if}
      </Collapsible>
    </CardContent>
  </Card>
  <Card>
    <CardContent>
      <Collapsible defaultOpen>
        {#snippet summary()}
          <h3 class="text-base font-semibold text-white">Pending review batches</h3>
        {/snippet}
        <div class="flex justify-end mb-3">
          <select
            aria-label="Review account"
            class="bg-bambu-dark text-white border border-bambu-dark-tertiary rounded px-2 py-1"
            value={selectedAccount ?? ''}
            onchange={(e) =>
              (selectedAccount = e.currentTarget.value ? Number(e.currentTarget.value) : undefined)}
          >
            <option value="">Select account</option>
            {#each accounts.data || [] as a (a.id)}
              <option value={a.id}>{a.display_name || a.remote_account_id}</option>
            {/each}
          </select>
        </div>
        {#each (reviews.data || []).filter((r) => r.status === 'pending') as batch (batch.id)}{@const selected =
            selectedRevisions[batch.id] || []}
          <div class="flex flex-wrap items-center gap-2 text-sm text-white py-2">
            <span>Batch {batch.id} · {batch.summary?.profiles || 0} profiles</span>
            <div class="flex flex-wrap gap-2">
              {#each batch.revisions as revision (revision.id)}
                <label class="flex items-center gap-1">
                  <input
                    type="checkbox"
                    aria-label={revision.display_name}
                    checked={selected.includes(revision.id)}
                    onchange={(e) =>
                      (selectedRevisions = {
                        ...selectedRevisions,
                        [batch.id]: e.currentTarget.checked
                          ? [...selected, revision.id]
                          : selected.filter((id) => id !== revision.id),
                      })}
                  />
                  {revision.display_name}
                </label>
              {/each}
            </div>
            <Button
              size="sm"
              disabled={!canUpdate || selected.length === 0}
              title={updateTitle}
              onclick={() => review.mutate({ id: batch.id, approved: true, revisionIds: selected })}
            >
              Approve selected
            </Button><Button
              size="sm"
              variant="danger"
              disabled={!canUpdate}
              title={updateTitle}
              onclick={() => review.mutate({ id: batch.id, approved: false })}
            >
              Reject
            </Button>
          </div>
        {/each}
      </Collapsible>
    </CardContent>
  </Card>
  <Card>
    <CardContent>
      <Collapsible defaultOpen>
        {#snippet summary()}
          <h3 class="text-base font-semibold text-white">Compatibility mappings</h3>
        {/snippet}
        <div class="flex flex-wrap gap-2 mb-3">
          <select
            aria-label="Catalog profile"
            value={profileId}
            onchange={(e) => (profileId = e.currentTarget.value)}
            class="bg-bambu-dark text-white border border-bambu-dark-tertiary rounded px-2 py-1"
          >
            <option value="">Profile</option>
            {#each (mappingProfiles.data || []).filter((p) => p.active && !p.tombstoned) as p (p.profile_id)}
              <option value={String(p.profile_id)}>{p.display_name}</option>
            {/each}
          </select><select
            aria-label="Physical printer"
            value={printerId}
            onchange={(e) => (printerId = e.currentTarget.value)}
            class="bg-bambu-dark text-white border border-bambu-dark-tertiary rounded px-2 py-1"
          >
            <option value="">Printer</option>
            {#each printers.data || [] as p (p.id)}
              <option value={String(p.id)}>{p.name}</option>
            {/each}
          </select><Button
            size="sm"
            disabled={!canUpdate || !profileId || !printerId}
            title={updateTitle}
            onclick={() => createMapping.mutate()}
          >
            Create mapping
          </Button>
        </div>
        <ul aria-label={$t('slicerCatalog.savedMappings')}>
          {#each mappings.data || [] as mapping (mapping.id)}{@const profile = profilesById.get(
              mapping.profile_id,
            )}
            {@const printer = printersById.get(mapping.printer_id)}
            <li class="flex items-center gap-2 text-sm text-white py-2">
              <div class="min-w-0 flex-1">
                <p class="break-words">
                  <span>
                    {profile?.display_name ||
                      $t(mappingProfiles.isPending ? 'common.loading' : 'slicerCatalog.profileUnavailable')}
                  </span>
                  {#if profile?.tombstoned}
                    <span class="ml-1 text-xs text-bambu-gray">{$t('slicerCatalog.retiredProfile')}</span>
                  {/if}
                  {' → '}
                  <span>
                    {printer?.name ||
                      $t(printers.isPending ? 'common.loading' : 'slicerCatalog.printerUnavailable')}
                  </span>
                  {#if printer && !printer.is_active}
                    <span class="ml-1 text-xs text-bambu-gray">{$t('slicerCatalog.inactivePrinter')}</span>
                  {/if}
                </p>
                <p class="mt-1 text-xs text-bambu-gray">
                  {$t('slicerCatalog.mappingIds', {
                    profileId: mapping.profile_id,
                    printerId: mapping.printer_id,
                  })}
                </p>
              </div>
              <Button
                size="sm"
                variant="danger"
                class="shrink-0"
                disabled={!canUpdate}
                title={updateTitle}
                onclick={() => deleteMapping.mutate(mapping.id)}
              >
                Delete
              </Button>
            </li>
          {/each}
        </ul>
      </Collapsible>
    </CardContent>
  </Card>
  {#if consentAccount}
    <div class="fixed inset-0 z-50 bg-black/70 flex items-center justify-center p-4">
      <Card className="max-w-md">
        <CardContent>
          <h3 class="text-lg font-semibold text-white">Share catalog account?</h3>
          {#if share.error && share.variables === consentAccount.id}
            <p role="alert">{share.error.message}</p>
          {/if}
          <p class="text-sm text-bambu-gray my-3">
            Sharing sends this account's catalog profiles to other authorized users.
          </p>
          <label class="flex gap-2 text-sm text-white">
            <input
              type="checkbox"
              checked={consentChecked}
              onchange={(e) => (consentChecked = e.currentTarget.checked)}
            /> I consent to sharing this account.
          </label>
          <div class="flex gap-2 mt-4">
            <Button disabled={share.isPending} variant="secondary" onclick={() => (consentAccount = null)}>Cancel</Button><Button
              disabled={!consentChecked || share.isPending}
              onclick={() => consentAccount && share.mutate(consentAccount.id)}
            >
              Confirm sharing
            </Button>
          </div>
        </CardContent>
      </Card>
    </div>
  {/if}
  {#if retireProfile}
    <div
      class="fixed inset-0 z-50 bg-black/70 flex items-center justify-center p-4"
      role="dialog"
      aria-modal="true"
      aria-labelledby="retire-profile-title"
    >
      <Card className="max-w-md">
        <CardContent>
          <h3 id="retire-profile-title" class="text-lg font-semibold text-white">
            Retire {retireProfile.display_name}?
          </h3>
          <p class="text-sm text-bambu-gray my-3">
            This tombstones the profile and disables bindings, defaults, rules, and preferences that still
            reference it. Historical jobs retain exact revisions.
          </p>
          {#if retire.error}
            <p class="mb-3 text-sm text-red-400" role="alert">
              {retire.error instanceof Error ? retire.error.message : 'Unable to retire profile'}
            </p>
          {/if}
          <div class="flex gap-2">
            <Button variant="secondary" disabled={retire.isPending} onclick={() => (retireProfile = null)}>
              Cancel
            </Button><Button
              variant="danger"
              disabled={retire.isPending}
              onclick={() => retireProfile && retire.mutate(retireProfile)}
            >
              Retire profile
            </Button>
          </div>
        </CardContent>
      </Card>
    </div>
  {/if}
</div>
