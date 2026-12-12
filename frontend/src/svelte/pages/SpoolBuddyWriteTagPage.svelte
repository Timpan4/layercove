<script lang="ts">
  import { createTimer } from './inventory/timer';
  import { api, spoolbuddyApi, type InventorySpool } from '../../api/client';
  import { getCurrencySymbol } from '../../utils/currency';
  import SpoolListItem from './inventory/SpoolListItem.svelte';
  import NewSpoolTouchForm from './inventory/NewSpoolTouchForm.svelte';
  import NfcStatusPanel from './inventory/NfcStatusPanel.svelte';
  import { createQuery } from './inventory/query.svelte';
  import { showToast } from '../toast.svelte';
  import { kiosk } from './inventory/kiosk.svelte';
  import { t as translations } from '../i18n';
  import { type Tab, type WriteStatus, isReplaceTagged } from './inventory/SpoolBuddyWriteTagPageTypes';

  const t = $derived($translations);
  const dismissTimer = createTimer();
  const sbState = $derived(kiosk.sbState);
  let activeTab = $state.raw<Tab>('existing');
  let selectedSpool = $state.raw<InventorySpool | null>(null);
  let selectedSource = $state<'local' | 'spoolman'>('local');
  let pending = $state.raw<{ deviceId: string; spoolId: number } | null>(null);
  let queuing = $state(false);
  let cancelling = $state(false);
  let searchQuery = $state.raw('');
  let writeStatus = $state.raw<WriteStatus>('idle');
  let writeMessage = $state.raw('');
  let untagging = $state.raw(false);
  let tagOnReader = $state.raw(false);
  let tagUid = $state.raw<string | null>(null);
  // Detect Spoolman mode — when the user has Spoolman as their inventory
  // backend, every read/write on this page must go to /spoolman/inventory/*
  // routes instead of /inventory/*. Without this branching, the picker
  // shows internal spools (which the user never created in Spoolman mode)
  // and the write-tag write path lands at the wrong backend (#1439).
  const spoolmanSettingsQuery = createQuery(() => ({
    queryKey: ['spoolman-settings'],
    queryFn: api.getSpoolmanSettings,
    staleTime: 5 * 60 * 1000,
  }));
  const { data: spoolmanSettings } = $derived(spoolmanSettingsQuery.current);
  const spoolmanModeReady = $derived(spoolmanSettings !== undefined && !spoolmanSettingsQuery.current.isError);
  const spoolmanMode = $derived(
    spoolmanSettings?.spoolman_enabled === 'true' && !!spoolmanSettings?.spoolman_url,
  );
  const source = $derived(spoolmanMode ? 'spoolman' : 'local');
  const spoolsQuery = createQuery(() => ({
    queryKey: [spoolmanMode ? 'spoolman-inventory-spools' : 'inventory-spools', 'write-tag'],
    queryFn: () => (spoolmanMode ? api.getSpoolmanInventorySpools(false) : api.getSpools(false)),
    refetchInterval: 10000,
    // Wait until we know which backend to talk to — otherwise the first
    // render fires getSpools (default spoolmanMode=false) and getSpoolman*
    // (after settings resolve), wasting one request and briefly showing
    // the wrong inventory.
    enabled: spoolmanModeReady,
  }));
  const { data: spools = [], refetch: refetchSpools } = $derived(spoolsQuery.current);
  const devicesQuery = createQuery(() => ({
    queryKey: ['spoolbuddy-devices'],
    queryFn: () => spoolbuddyApi.getDevices(),
    refetchInterval: 5000,
  }));
  const { data: devices = [] } = $derived(devicesQuery.current);
  const settingsQuery = createQuery(() => ({
    queryKey: ['settings'],
    queryFn: api.getSettings,
  }));
  const { data: settings } = $derived(settingsQuery.current);
  const device = $derived(sbState.deviceId
    ? devices.find((candidate) => candidate.device_id === sbState.deviceId)
    : devices.length === 1 ? devices[0] : undefined);
  const deviceOnline = $derived(!!device && (sbState.deviceOnline || device.online));
  const currencySymbol = $derived(getCurrencySymbol(settings?.currency || 'USD'));
  // Filter spools based on tab
  const filteredSpools = $derived.by(() => {
    let list: InventorySpool[];
    if (activeTab === 'existing') {
      list = spools.filter((s) => !isReplaceTagged(s) && !s.archived_at);
    } else if (activeTab === 'replace') {
      list = spools.filter((s) => isReplaceTagged(s) && !s.archived_at);
    } else {
      return [];
    }

    if (searchQuery) {
      const q = searchQuery.toLowerCase();
      list = list.filter(
        (s) =>
          s.material?.toLowerCase().includes(q) ||
          s.color_name?.toLowerCase().includes(q) ||
          s.brand?.toLowerCase().includes(q) ||
          s.subtype?.toLowerCase().includes(q),
      );
    }

    return list;
  });
  // Listen for tag events
  const handleUnknownTag = (e: Event) => {
    const detail = (e as CustomEvent).detail;
    const sak = detail.sak ?? detail.data?.sak;
    if (sak === 0x00) {
      tagOnReader = true;
      tagUid = detail.tag_uid ?? detail.data?.tag_uid ?? null;
    }
  };
  const handleTagMatched = (e: Event) => {
    const detail = (e as CustomEvent).detail;
    // Tag is on the reader — could be used for replace flow
    tagOnReader = true;
    tagUid = detail.tag_uid ?? detail.data?.tag_uid ?? null;
  };
  const handleTagRemoved = () => {
    tagOnReader = false;
    tagUid = null;
  };
  function matchesWrite(event: Event) {
    const detail = (event as CustomEvent).detail;
    return pending !== null && (detail?.device_id ?? detail?.data?.device_id) === pending.deviceId &&
      (detail?.spool_id ?? detail?.data?.spool_id) === pending.spoolId;
  }
  const handleTagWritten = (e: Event) => {
    if (matchesWrite(e)) {
      pending = null;
      writeStatus = 'success';
      writeMessage = t('spoolbuddy.writeTag.writeSuccess', 'Tag written successfully!');
      refetchSpools();
      dismissTimer.schedule(() => {
        writeStatus = 'idle';
        selectedSpool = null;
        writeMessage = '';
      }, 5000);
    }
  };
  const handleWriteFailed = (e: Event) => {
    const detail = (e as CustomEvent).detail;
    if (matchesWrite(e)) {
      pending = null;
      writeStatus = 'error';
      writeMessage =
        detail.message ?? detail.data?.message ?? t('spoolbuddy.writeTag.writeFailed', 'Write failed');
    }
  };
  $effect(() => {
    window.addEventListener('spoolbuddy-unknown-tag', handleUnknownTag);
    window.addEventListener('spoolbuddy-tag-matched', handleTagMatched);
    window.addEventListener('spoolbuddy-tag-removed', handleTagRemoved);
    window.addEventListener('spoolbuddy-tag-written', handleTagWritten);
    window.addEventListener('spoolbuddy-tag-write-failed', handleWriteFailed);
    return () => {
      window.removeEventListener('spoolbuddy-unknown-tag', handleUnknownTag);
      window.removeEventListener('spoolbuddy-tag-matched', handleTagMatched);
      window.removeEventListener('spoolbuddy-tag-removed', handleTagRemoved);
      window.removeEventListener('spoolbuddy-tag-written', handleTagWritten);
      window.removeEventListener('spoolbuddy-tag-write-failed', handleWriteFailed);
    };
  });
  // Clear selection when switching tabs
  $effect(() => {
    void activeTab;
    dismissTimer.cancel();

    selectedSpool = null;
    writeStatus = 'idle';
    writeMessage = '';
    searchQuery = '';
  });
  $effect.pre(() => {
    if (selectedSpool && selectedSource !== source && !pending && spoolmanModeReady) {
      selectedSpool = null;
    }
  });
  const handleWriteTag = async () => {
    if (!selectedSpool || !device || !canWrite || pending || queuing) return;
    dismissTimer.cancel();
    const target = { deviceId: device.device_id, spoolId: selectedSpool.id };
    pending = target;
    queuing = true;
    writeStatus = 'writing';
    writeMessage = t('spoolbuddy.writeTag.waiting', 'Waiting for SpoolBuddy...');
    try {
      const resp = await spoolbuddyApi.writeTag(
        target.deviceId,
        target.spoolId,
        selectedSource,
      );
      if (resp?.warnings?.length) {
        for (const w of resp.warnings) {
          showToast(w, 'warning');
        }
      }
    } catch {
      if (pending !== target) return;
      pending = null;
      writeStatus = 'error';
      writeMessage = t('spoolbuddy.writeTag.queueFailed', 'Failed to queue write command');
    } finally {
      queuing = false;
    }
  };
  const handleCancelWrite = async () => {
    const target = pending;
    if (!target || cancelling || queuing) return;
    cancelling = true;
    try {
      await spoolbuddyApi.cancelWrite(target.deviceId);
      if (pending !== target) return;
      pending = null;
      writeStatus = 'idle';
      writeMessage = '';
    } catch (reason) {
      if (pending === target) writeMessage = reason instanceof Error ? reason.message : t('common.error');
    } finally {
      cancelling = false;
    }
  };
  const handleUntagSpool = async () => {
    if (!selectedSpool || !isReplaceTagged(selectedSpool) || pending || untagging ||
        !spoolmanModeReady || selectedSource !== source) return;
    untagging = true;
    writeStatus = 'idle';
    writeMessage = '';
    try {
      if (selectedSource === 'spoolman') {
        // Spoolman variant doesn't accept data_origin (managed Spoolman-side).
        await api.linkTagToSpoolmanSpool(selectedSpool.id, {
          tag_uid: '',
          tray_uuid: '',
        });
      } else {
        await api.linkTagToSpool(selectedSpool.id, {
          tag_uid: '',
          tray_uuid: '',
          data_origin: 'manual',
        });
      }
      await refetchSpools();
      selectedSpool = null;
      writeStatus = 'success';
      writeMessage = t('spoolbuddy.writeTag.untagSuccess', 'Tag removed from spool');
      dismissTimer.schedule(() => {
        writeStatus = 'idle';
        writeMessage = '';
      }, 2500);
    } catch {
      writeStatus = 'error';
      writeMessage = t('spoolbuddy.writeTag.untagFailed', 'Failed to remove tag from spool');
    } finally {
      untagging = false;
    }
  };
  const handleSpoolCreated = (createdSpool: InventorySpool, createdInSpoolman: boolean) => {
    if (pending || activeTab !== 'new' || createdInSpoolman !== spoolmanMode) return;
    selectedSource = createdInSpoolman ? 'spoolman' : 'local';
    selectedSpool = createdSpool;
    writeStatus = 'idle';
    writeMessage = '';
    void refetchSpools();
  };
  const canWrite = $derived(
    selectedSpool && deviceOnline && spoolmanModeReady && selectedSource === source &&
      !untagging && !pending && writeStatus !== 'success',
  );
</script>

<div class="flex flex-col h-full">
  <div class="flex border-b border-bambu-dark-tertiary shrink-0">
    {#each [{ key: 'existing' as Tab, label: t('spoolbuddy.writeTag.tabExisting', 'Existing Spool') }, { key: 'new' as Tab, label: t('spoolbuddy.writeTag.tabNew', 'New Spool') }, { key: 'replace' as Tab, label: t('spoolbuddy.writeTag.tabReplace', 'Replace Tag') }] as tab (tab.key)}
      <button
        disabled={!!pending || untagging || !spoolmanModeReady}
        onclick={() => (activeTab = tab.key)}
        class={`flex-1 py-3 text-sm font-medium transition-colors ${
          activeTab === tab.key
            ? 'text-bambu-green border-b-2 border-bambu-green bg-bambu-dark'
            : 'text-zinc-400 hover:text-zinc-200 hover:bg-bambu-dark-tertiary'
        }`}
      >
        {tab.label}
      </button>
    {/each}
  </div>

  <div class="flex flex-1 overflow-hidden">
    <div inert={!!pending || untagging} class="flex-1 flex flex-col overflow-hidden border-r border-bambu-dark-tertiary">
      {#if spoolmanSettingsQuery.current.isError}
        <div role="alert">{spoolmanSettingsQuery.current.error.message}
          <button onclick={() => void spoolmanSettingsQuery.current.refetch()}>{t('common.retry')}</button>
        </div>
      {:else if !spoolmanModeReady}
        <p role="status">{t('common.loading')}</p>
      {:else if activeTab === 'new'}{#key source}<NewSpoolTouchForm
          {currencySymbol}
          onCreated={handleSpoolCreated}
          {selectedSpool}
          {spoolmanMode}
          {t}
        />{/key}{:else}
        <div class="p-3 shrink-0">
          <input
            type="text"
            value={searchQuery}
            oninput={(e) => (searchQuery = e.currentTarget.value)}
            placeholder={t('spoolbuddy.writeTag.searchPlaceholder', 'Search by material, color, brand...')}
            class="w-full px-3 py-2 bg-bambu-dark-tertiary border border-bambu-dark-tertiary rounded text-sm text-white placeholder-zinc-500 focus:outline-none focus:border-bambu-green"
          />
        </div>

        <div class="flex-1 overflow-y-auto px-3 pb-3 space-y-2">
          {#if filteredSpools.length === 0}<div class="text-center text-zinc-500 py-8 text-sm">
              {activeTab === 'existing'
                ? t('spoolbuddy.writeTag.noUntaggedSpools', 'No spools without tags')
                : t('spoolbuddy.writeTag.noTaggedSpools', 'No spools with tags')}
            </div>{:else}{#each filteredSpools as spool (spool.id)}
              <SpoolListItem
                {spool}
                selected={selectedSpool?.id === spool.id}
                showTag={activeTab === 'replace'}
                onClick={() => {
                  if (pending || untagging) return;
                  dismissTimer.cancel();
                  selectedSource = source;
                  selectedSpool = spool;
                  writeStatus = 'idle';
                  writeMessage = '';
                }}
              />
            {/each}{/if}
        </div>
      {/if}
    </div>

    <div class="w-[340px] flex flex-col items-center justify-center p-6 shrink-0">
      <NfcStatusPanel
        {writeStatus}
        {writeMessage}
        {selectedSpool}
        {tagOnReader}
        {tagUid}
        {deviceOnline}
        canWrite={!!canWrite}
        isReplace={activeTab === 'replace'}
        canUntag={spoolmanModeReady && selectedSource === source && activeTab === 'replace' && !!selectedSpool && isReplaceTagged(selectedSpool)}
        cancelDisabled={queuing || cancelling}
        {untagging}
        onWrite={handleWriteTag}
        onUntag={handleUntagSpool}
        onCancel={handleCancelWrite}
        onRetry={() => {
          writeStatus = 'idle';
          writeMessage = '';
        }}
        {t}
      />
    </div>
  </div>
</div>
