<script lang="ts">
  import { type InventorySpool } from '../../../api/client';
  import { getSwatchStyle } from '../../../utils/colors';
  import NfcIcon from './NfcIcon.svelte';
  import { styles } from './styles';
  import { isReplaceTagged, type WriteStatus } from './SpoolBuddyWriteTagPageTypes';

  let {
    writeStatus,
    writeMessage,
    selectedSpool,
    tagOnReader,
    tagUid,
    deviceOnline,
    canWrite,
    isReplace,
    canUntag,
    untagging,
    onWrite,
    onUntag,
    cancelDisabled = false,
    onCancel,
    onRetry,
    t,
  }: {
    writeStatus: WriteStatus;
    writeMessage: string;
    selectedSpool: InventorySpool | null;
    tagOnReader: boolean;
    tagUid: string | null;
    deviceOnline: boolean;
    canWrite: boolean;
    isReplace: boolean;
    canUntag: boolean;
    untagging: boolean;
    onWrite: () => void;
    onUntag: () => void;
    cancelDisabled?: boolean;
    onCancel: () => void;
    onRetry: () => void;
    t: (key: string, fallback: string) => string;
  } = $props();
  // Spool selected — show summary + write button. Use getSwatchStyle so
  // transparent (Clear) spools render a checkerboard rather than collapsing
  // to solid black (#1545).
  const spoolColorStyle = $derived(
    selectedSpool?.rgba ? getSwatchStyle(selectedSpool.rgba) : { backgroundColor: '#666' },
  );
</script>

{#if writeStatus === 'success'}<div class="flex flex-col items-center text-center space-y-4">
    <div class="w-16 h-16 rounded-full bg-green-500/20 flex items-center justify-center">
      <svg class="w-8 h-8 text-green-400" fill="none" viewBox="0 0 24 24" stroke="currentColor">
        <path stroke-linecap="round" stroke-linejoin="round" stroke-width={2} d="M5 13l4 4L19 7" />
      </svg>
    </div>
    <p class="text-green-400 font-medium">{writeMessage}</p>
    {#if selectedSpool}<p class="text-zinc-400 text-sm">
        {selectedSpool.brand ? `${selectedSpool.brand} ` : ''}{selectedSpool.material}
        {selectedSpool.color_name ? ` - ${selectedSpool.color_name}` : ''}
      </p>{/if}
  </div>{:else if writeStatus === 'error'}<div class="flex flex-col items-center text-center space-y-4">
    <div class="w-16 h-16 rounded-full bg-red-500/20 flex items-center justify-center">
      <svg class="w-8 h-8 text-red-400" fill="none" viewBox="0 0 24 24" stroke="currentColor">
        <path stroke-linecap="round" stroke-linejoin="round" stroke-width={2} d="M6 18L18 6M6 6l12 12" />
      </svg>
    </div>
    <p class="text-red-400 font-medium">{writeMessage}</p>
    <button
      onclick={onRetry}
      class="px-4 py-2 bg-bambu-dark-tertiary hover:bg-bambu-dark-secondary text-white text-sm rounded transition-colors"
    >
      {t('spoolbuddy.writeTag.tryAgain', 'Try Again')}
    </button>
  </div>{:else if writeStatus === 'writing'}<div class="flex flex-col items-center text-center space-y-4">
    <div class="relative w-16 h-16">
      <div class="absolute inset-0 rounded-full border-2 border-bambu-green/30 animate-ping"></div>
      <div class="absolute inset-2 rounded-full border-2 border-bambu-green/50 animate-pulse"></div>
      <div class="absolute inset-0 flex items-center justify-center">
        <NfcIcon className="w-8 h-8 text-bambu-green" />
      </div>
    </div>
    <p class="text-bambu-green font-medium">{t('spoolbuddy.writeTag.writing', 'Writing tag...')}</p>
    <p class="text-zinc-500 text-xs">{writeMessage}</p>
    <button
      onclick={onCancel} disabled={cancelDisabled}
      class="px-4 py-2 bg-bambu-dark-tertiary hover:bg-bambu-dark-secondary text-zinc-400 text-sm rounded transition-colors"
    >
      {t('spoolbuddy.writeTag.cancel', 'Cancel')}
    </button>
  </div>{:else if !deviceOnline}<div class="flex flex-col items-center text-center space-y-3">
    <NfcIcon className="w-12 h-12 text-zinc-600" />
    <p class="text-zinc-500 text-sm">{t('spoolbuddy.writeTag.deviceOffline', 'SpoolBuddy is offline')}</p>
  </div>{:else if !selectedSpool}<div class="flex flex-col items-center text-center space-y-3">
    <NfcIcon className="w-12 h-12 text-zinc-600" />
    <p class="text-zinc-400 text-sm">
      {t('spoolbuddy.writeTag.selectSpool', 'Select a spool, then place a blank NTAG on the reader')}
    </p>
  </div>{:else}<div class="flex flex-col items-center text-center space-y-4 w-full">
    <div class="relative w-16 h-16">
      {#if tagOnReader}
        <div class="absolute inset-0 rounded-full bg-bambu-green/10"></div>
        <div class="absolute inset-0 flex items-center justify-center">
          <NfcIcon className="w-8 h-8 text-bambu-green" />
        </div>
      {:else}
        <div class="absolute inset-0 rounded-full border-2 border-zinc-600 animate-pulse"></div>
        <div class="absolute inset-0 flex items-center justify-center">
          <NfcIcon className="w-8 h-8 text-zinc-500" />
        </div>
      {/if}
    </div>
    {#if tagOnReader}<div class="space-y-1">
        <p class="text-bambu-green text-sm font-medium">
          {t('spoolbuddy.writeTag.tagReady', 'Tag detected — ready to write')}
        </p>
        {#if tagUid}<p class="text-zinc-500 text-xs font-mono">{tagUid}</p>{/if}
      </div>{:else}<p class="text-zinc-400 text-sm">
        {t('spoolbuddy.writeTag.placeTag', 'Place an NTAG on the reader')}
      </p>{/if}

    <div class="w-full bg-bambu-dark-secondary rounded-lg p-3 space-y-2">
      <div class="flex items-center gap-3">
        <div class="w-8 h-8 rounded-full border border-white/10 shrink-0" use:styles={spoolColorStyle}></div>
        <div class="text-left min-w-0">
          <p class="text-white text-sm font-medium truncate">
            {selectedSpool.brand ? `${selectedSpool.brand} ` : ''}{selectedSpool.material}
          </p>
          {#if selectedSpool.color_name}<p class="text-zinc-400 text-xs">{selectedSpool.color_name}</p>{/if}
        </div>
      </div>
      <div class="text-xs text-zinc-500">{selectedSpool.label_weight}g</div>
    </div>

    {#if isReplace && isReplaceTagged(selectedSpool)}<p class="text-yellow-500/80 text-xs">
        {t('spoolbuddy.writeTag.replaceWarning', 'Old tag will be unlinked. New tag will replace it.')}
      </p>{/if}

    <button
      onclick={onWrite}
      disabled={!canWrite}
      class="w-full py-3 bg-bambu-green hover:bg-bambu-green/80 disabled:opacity-40 disabled:cursor-not-allowed text-white font-medium rounded-lg transition-colors text-sm"
    >
      {isReplace
        ? t('spoolbuddy.writeTag.replaceTag', 'Replace Tag')
        : t('spoolbuddy.writeTag.writeTag', 'Write Tag')}
    </button>
    {#if isReplace && canUntag}<button
        onclick={onUntag}
        disabled={untagging}
        class="w-full py-2.5 bg-bambu-dark-tertiary hover:bg-bambu-dark-secondary disabled:opacity-40 disabled:cursor-not-allowed text-zinc-200 rounded-lg transition-colors text-sm"
      >
        {untagging
          ? t('spoolbuddy.writeTag.untagging', 'Removing tag...')
          : t('spoolbuddy.writeTag.untagSpool', 'Untag Selected Spool')}
      </button>{/if}
  </div>{/if}
