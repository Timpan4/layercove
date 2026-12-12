<script lang="ts">
  import { api, type SlicerCatalogProfile } from '../../../api/client';
  import { createQuery } from '../inventory/query.svelte';
  import Button from '../../Button.svelte';
  import Collapsible from './Collapsible.svelte';
  let {
    profile,
    revisionsOpen,
    onToggleRevisions,
    canUpdate,
    updateTitle,
    onLifecycle,
    onRetire,
  }: {
    profile: SlicerCatalogProfile;
    revisionsOpen: boolean;
    onToggleRevisions: (open: boolean) => void;
    canUpdate: boolean;
    updateTitle?: string;
    onLifecycle: (revisionId: number, rollback: boolean) => void;
    onRetire: () => void;
  } = $props();
  const revisionQueryObserver = createQuery(() => ({
    queryKey: ['slicerCatalogProfileRevisions', profile.profile_id],
    queryFn: () => api.listSlicerCatalogProfileRevisions(profile.profile_id),
    enabled: revisionsOpen,
  }));
  const revisionQuery = $derived(revisionQueryObserver.current);
  const revisions = $derived(revisionQuery.data ?? []);
  const compatibility = $derived(
    Object.entries(profile.compatibility_metadata || {})
      .map(([key, value]) => `${key}: ${String(value)}`)
      .join(' · '),
  );
  const activeRevisionId = $derived(
    profile.active_revision_id === undefined
      ? (revisions.find((revision) => revision.active)?.id ?? null)
      : profile.active_revision_id,
  );
</script>

<article aria-label={profile.display_name} class="rounded border border-bambu-dark-tertiary p-2 text-sm">
  <div class="flex flex-wrap items-center gap-2">
    <span class="text-white font-medium">{profile.display_name}</span>
    <span class="text-bambu-gray">{profile.source} · {profile.account_name || profile.account_id}</span>
    {#if compatibility}
      <span class="text-bambu-gray">{compatibility}</span>
    {/if}
    <span class={profile.stale ? 'text-amber-400' : 'text-green-400'}>
      {profile.stale ? 'stale' : 'current'}
    </span>
    {#if profile.tombstoned}
      <span class="text-red-400">tombstone</span>
    {/if}
    {#if !activeRevisionId}
      <span class="text-amber-400">not active</span>
    {/if}
    {#if !profile.tombstoned}
      <Button
        class="ml-auto"
        size="sm"
        variant="danger"
        disabled={!canUpdate}
        title={updateTitle}
        onclick={onRetire}
      >
        Retire
      </Button>
    {/if}
  </div>
  <Collapsible className="mt-2" open={revisionsOpen} onToggle={onToggleRevisions}>
    {#snippet summary()}Revisions{/snippet}
    {#if revisionQuery.isLoading}
      <p class="text-bambu-gray" role="status">Loading revisions…</p>
    {/if}
    {#if revisionQuery.isError}
      <p class="text-red-400" role="alert">Unable to load revisions.</p>
    {/if}
    <div class="space-y-1">
      {#each revisions as revision (revision.id)}{@const rollback =
          activeRevisionId !== null && revision.id < activeRevisionId}
        {@const canActivate = revision.review_state === 'approved' && !revision.active}
        <div class="flex flex-wrap items-center gap-2 rounded bg-bambu-dark px-2 py-1">
          <span class="text-white">Revision {revision.id}</span>
          <span class="text-bambu-gray">{revision.review_state} · {revision.content_hash.slice(0, 12)}</span>
          {#if revision.active}
            <span class="text-green-400">active</span>
          {/if}
          {#if canActivate}
            <Button
              class="ml-auto"
              size="sm"
              variant={rollback ? 'secondary' : 'primary'}
              disabled={!canUpdate}
              title={updateTitle}
              onclick={() => onLifecycle(revision.id, rollback)}
            >
              {rollback ? 'Rollback' : 'Activate'}
            </Button>
          {/if}
        </div>
      {/each}
    </div>
  </Collapsible>
</article>
