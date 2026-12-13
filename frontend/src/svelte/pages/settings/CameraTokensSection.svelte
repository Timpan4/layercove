<script lang="ts">
  import { api, type LongLivedCameraToken } from '../../../api/client';
  import CreateTokenForm from './CreateTokenForm.svelte';
  import ConfirmRevokeModal from './ConfirmRevokeModal.svelte';
  import JustCreatedModal from './JustCreatedModal.svelte';
  import TokenTable from './TokenTable.svelte';
  import { t } from '../../i18n';
  import { showToast } from '../../toast.svelte';
  import { auth } from '../../auth.svelte';

  const user = $derived(auth.user);
  const isAdmin = $derived(auth.isAdmin);

  let myTokens = $state.raw<LongLivedCameraToken[]>([]);

  let allTokens = $state.raw<LongLivedCameraToken[]>([]);

  let userIdToName = $state.raw<Map<number, string>>(new Map());

  let loading = $state(true);

  let justCreated = $state.raw<LongLivedCameraToken | null>(null);

  let pendingRevoke = $state.raw<LongLivedCameraToken | null>(null);

  let refreshGeneration = 0;
  const refresh = async (includeOthers = isAdmin) => {
    const generation = ++refreshGeneration;
    loading = true;
    try {
      const mine = await api.listMyLongLivedCameraTokens();
      if (generation !== refreshGeneration) return;
      myTokens = mine;
      if (includeOthers) {
        const all = await api.listAllLongLivedCameraTokens();
        if (generation !== refreshGeneration) return;
        allTokens = all;
        // Username lookup: best-effort from the users API. If it errors
        // (e.g. permission missing for some reason), the table still renders
        // with the numeric user_id as fallback.
        try {
          const users = await api.getUsers();
          if (generation !== refreshGeneration) return;
          userIdToName = new Map(users.map((u: { id: number; username: string }) => [u.id, u.username]));
        } catch {
          if (generation !== refreshGeneration) return;
          userIdToName = new Map();
        }
      }
    } catch (err) {
      if (generation !== refreshGeneration) return;
      showToast(
        err instanceof Error ? err.message : $t('cameraTokens.toast.loadFailed', 'Failed to load tokens'),
        'error',
      );
    } finally {
      if (generation === refreshGeneration) loading = false;
    }
  };

  $effect(() => {
    void refresh(isAdmin);
  });

  // Open the confirmation modal. The actual delete fires from
  // ``confirmRevoke`` once the user clicks through.
  const requestRevoke = (id: number) => {
    const target = [...myTokens, ...allTokens].find((tok) => tok.id === id);
    if (target) {
      pendingRevoke = target;
    }
  };

  const confirmRevoke = async () => {
    if (!pendingRevoke) return;
    const id = pendingRevoke.id;
    pendingRevoke = null;
    try {
      await api.revokeLongLivedCameraToken(id);
      showToast($t('cameraTokens.toast.revoked', 'Token revoked'));
      await refresh();
    } catch (err) {
      showToast(
        err instanceof Error ? err.message : $t('cameraTokens.toast.revokeFailed', 'Failed to revoke token'),
        'error',
      );
    }
  };

  const otherUsersTokens = $derived(allTokens.filter((t) => t.user_id !== user?.id));
</script>

<p class="text-sm text-bambu-gray mb-4">
  {$t(
    'cameraTokens.description',
    'Long-lived tokens for embedding the camera stream into Home Assistant, Frigate, kiosks, or any other tool that needs a stable URL. Each token is camera-stream-only and can be revoked at any time.',
  )}
</p>

<CreateTokenForm
  onCreated={(token) => {
    justCreated = token;
    void refresh();
  }}
/>

<div class="mb-6">
  <h3 class="text-base font-semibold text-white mb-3">
    {$t('cameraTokens.list.myTitle', 'My tokens')}
  </h3>
  {#if loading}<p class="text-sm text-bambu-gray">
      {$t('cameraTokens.loading', 'Loading…')}
    </p>{:else}<TokenTable
      tokens={myTokens}
      onRevoke={requestRevoke}
      emptyMessage={$t('cameraTokens.list.empty', 'No tokens yet.')}
    />{/if}
</div>

{#if isAdmin}<div>
    <h3 class="text-base font-semibold text-white mb-3">
      {$t('cameraTokens.list.allTitle', 'All users (admin view)')}
    </h3>
    <TokenTable
      tokens={otherUsersTokens}
      showOwner
      {userIdToName}
      onRevoke={requestRevoke}
      emptyMessage={$t('cameraTokens.list.empty', 'No tokens yet.')}
    />
  </div>{/if}

{#if justCreated}<JustCreatedModal token={justCreated} onClose={() => (justCreated = null)} />{/if}

{#if pendingRevoke}<ConfirmRevokeModal
    token={pendingRevoke}
    onConfirm={() => void confirmRevoke()}
    onCancel={() => (pendingRevoke = null)}
  />{/if}
