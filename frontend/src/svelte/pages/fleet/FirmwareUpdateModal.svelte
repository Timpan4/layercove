<script lang="ts">
  import { compareFwVersions } from '../../../utils/firmwareVersion';
  import { Box, AlertCircle, Loader2, Download, CheckCircle } from '@lucide/svelte';
  import {
    firmwareApi,
    type Printer,
    type FirmwareUpdateInfo,
    type FirmwareUploadStatus,
  } from '../../../api/client';
  import Card from './Card.svelte';
  import CardContent from './CardContent.svelte';
  import Button from '../../Button.svelte';
  import { createQuery, createMutation, queryClient } from './queries.svelte';
  import { t } from '../../i18n';
  import { hasPermission } from '../../auth.svelte';
  import { showToast } from '../../toast.svelte';
  import { untrack } from 'svelte';
  import { inlineStyles } from './dom';

  let {
    printer,
    firmwareInfo,
    onClose,
  }: {
    printer: Printer;
    firmwareInfo: FirmwareUpdateInfo;
    onClose: () => void;
  } = $props();
  const canUpdate = $derived(hasPermission('firmware:update'));
  let uploadStatus = $state.raw<FirmwareUploadStatus | null>(null);
  let isUploading = $state.raw(false);
  let selectedVersion = $state.raw<string | null>(
    untrack(() => (firmwareInfo.update_available ? firmwareInfo.latest_version : null)),
  );
  const prepareInfoQuery = createQuery(() => ({
    queryKey: ['firmwarePrepare', printer.id, selectedVersion],
    queryFn: () => firmwareApi.prepareUpload(printer.id, selectedVersion ?? undefined),
    staleTime: 30000,
    enabled: !!selectedVersion && canUpdate && !isUploading,
  }));
  const { data: prepareInfo, isLoading: isPreparing } = $derived(prepareInfoQuery.current);
  const uploadMutation = createMutation({
    mutationFn: () => firmwareApi.startUpload(printer.id, selectedVersion ?? undefined),
    onSuccess: () => {
      isUploading = true;
    },
    onError: (error: Error) => {
      showToast(
        $t('printers.firmwareModal.uploadFailed', {
          error: error.message,
        }),
        'error',
      );
      isUploading = false;
    },
  });
  $effect(() => {
    if (!isUploading) return;
    const printerId = printer.id;
    let cancelled = false;
    let next = window.setTimeout(poll, 2000);
    async function poll() {
      try {
        const status = await firmwareApi.getUploadStatus(printerId);
        if (cancelled) return;
        uploadStatus = status;
        if (status.status === 'complete' || status.status === 'error') {
          isUploading = false;
          if (status.status === 'complete') {
            showToast($t('printers.firmwareModal.uploadedToast'), 'success');
            void queryClient.invalidateQueries({ queryKey: ['firmwareUpdate', printerId] });
          }
          return;
        }
      } catch {
        // A transient status failure doesn't mean the upload stopped.
      }
      if (!cancelled) next = window.setTimeout(poll, 2000);
    }
    return () => {
      cancelled = true;
      clearTimeout(next);
    };
  });
  const handleStartUpload = () => {
    uploadStatus = null;
    uploadMutation.mutate();
  };
</script>

<div class="fixed inset-0 bg-black/50 flex items-center justify-center z-50">
  <Card class="w-full max-w-md mx-4">
    <CardContent>
      <div class="flex items-start gap-3 mb-4">
        <div
          class={`p-2 rounded-full ${firmwareInfo.update_available ? 'bg-orange-100 dark:bg-orange-500/20' : 'bg-status-ok/20'}`}
        >
          {#if firmwareInfo.update_available}<Download
              class="w-5 h-5 text-orange-600 dark:text-orange-400"
            />{:else}<CheckCircle class="w-5 h-5 text-status-ok" />{/if}
        </div>
        <div class="flex-1">
          <h3 class="text-lg font-semibold text-white">
            {firmwareInfo.update_available
              ? $t('printers.firmwareModal.title')
              : $t('printers.firmwareModal.titleUpToDate')}
          </h3>
          <p class="text-sm text-bambu-gray mt-1">
            {printer.name}
          </p>
        </div>
      </div>

      <div>
        {#snippet releaseNotes()}
          {@const selectedEntry = selectedVersion
            ? firmwareInfo.available_versions?.find((v) => v.version === selectedVersion)
            : null}
          {@const displayVersion = selectedVersion ?? firmwareInfo.latest_version}
          {@const displayNotes = selectedEntry?.release_notes ?? firmwareInfo.release_notes}
          {@const showSecondLine = !!displayVersion && displayVersion !== firmwareInfo.current_version}
          <div class="bg-bambu-dark rounded-lg p-3 mb-4">
            <div class="flex justify-between items-center text-sm">
              <span class="text-bambu-gray">{$t('printers.firmwareModal.currentVersion')}</span>
              <span class={`font-mono ${showSecondLine ? 'text-white' : 'text-status-ok'}`}>
                {firmwareInfo.current_version || $t('common.unknown')}
              </span>
            </div>
            {#if showSecondLine}<div class="flex justify-between items-center text-sm mt-1">
                <span class="text-bambu-gray">{$t('printers.firmwareModal.latestVersion')}</span>
                <span class="text-orange-700 dark:text-orange-400 font-mono">{displayVersion}</span>
              </div>{/if}
            {#if displayNotes}{#key displayVersion ?? 'none'}<details
                  class="mt-3 text-sm"
                  open={!showSecondLine}
                >
                  <summary
                    class={`cursor-pointer hover:underline ${showSecondLine ? 'text-orange-700 dark:text-orange-400' : 'text-status-ok'}`}
                  >
                    {$t('printers.firmwareModal.releaseNotes')}
                  </summary>
                  <div class="mt-2 text-bambu-gray text-xs max-h-40 overflow-y-auto whitespace-pre-wrap">
                    {displayNotes}
                  </div>
                </details>{/key}{/if}
          </div>{/snippet}{@render releaseNotes()}
      </div>

      {#if firmwareInfo.available_versions && firmwareInfo.available_versions.length > 0 && !isUploading && uploadStatus?.status !== 'complete'}<div
          class="mb-4"
        >
          <div class="text-xs text-bambu-gray mb-2">{$t('printers.firmwareModal.availableVersions')}</div>
          <div
            class="max-h-56 overflow-y-auto border border-bambu-dark-tertiary rounded-lg divide-y divide-bambu-dark-tertiary"
          >
            {#each firmwareInfo.available_versions as v (v.version)}
              {@const isCurrent = firmwareInfo.current_version === v.version}
              {@const isSelected = selectedVersion === v.version}
              {@const cmp = firmwareInfo.current_version
                ? compareFwVersions(v.version, firmwareInfo.current_version)
                : 0}
              {@const relLabel = isCurrent
                ? $t('printers.firmwareModal.currentBadge')
                : cmp > 0
                  ? $t('printers.firmwareModal.newerBadge')
                  : $t('printers.firmwareModal.olderBadge')}
              {@const relClass = isCurrent
                ? 'text-bambu-gray'
                : cmp > 0
                  ? 'text-orange-700 dark:text-orange-400'
                  : 'text-blue-700 dark:text-blue-400'}
              <button
                type="button"
                disabled={!v.file_available || !canUpdate || isCurrent}
                onclick={() => (selectedVersion = v.version)}
                class={`w-full text-left px-3 py-2 text-sm flex items-center justify-between gap-2 transition-colors ${isSelected ? 'bg-orange-50 dark:bg-orange-500/10' : 'hover:bg-bambu-dark'} ${!v.file_available || !canUpdate || isCurrent ? 'opacity-60 cursor-not-allowed' : 'cursor-pointer'}`}
              >
                <div class="flex items-center gap-2 min-w-0">
                  <span class="font-mono text-white">{v.version}</span>
                  <span class={`text-xs ${relClass}`}>{relLabel}</span>
                </div>
                <span
                  class={`text-xs px-2 py-0.5 rounded-full ${isCurrent ? 'bg-blue-50 dark:bg-blue-500/15 text-blue-700 dark:text-blue-400 border border-blue-300 dark:border-blue-500/30' : v.file_available ? 'bg-bambu-green/15 text-bambu-green border border-bambu-green/30' : 'bg-bambu-gray/10 text-bambu-gray border border-bambu-gray/30'}`}
                >
                  {isCurrent
                    ? $t('printers.firmwareModal.installed')
                    : v.file_available
                      ? $t('printers.firmwareModal.usable')
                      : $t('printers.firmwareModal.unavailable')}
                </span>
              </button>
            {/each}
          </div>
        </div>{/if}

      {#if !!selectedVersion}{#if isPreparing}<div
            class="flex items-center gap-2 text-bambu-gray text-sm mb-4"
          >
            <Loader2 class="w-4 h-4 animate-spin" />
            {$t('printers.firmwareModal.checkingPrereqs')}
          </div>{:else}{#if prepareInfo && !isUploading && !uploadStatus}<div class="mb-4">
              {#if prepareInfo.can_proceed}<div class="flex items-center gap-2 text-bambu-green text-sm">
                  <Box class="w-4 h-4" />
                  {$t('printers.firmwareModal.sdCardReady')}
                </div>{:else}<div class="space-y-1">
                  {#each prepareInfo.errors as error, i (i)}
                    <div class="flex items-center gap-2 text-red-700 dark:text-red-400 text-sm">
                      <AlertCircle class="w-4 h-4 flex-shrink-0" />
                      {error}
                    </div>
                  {/each}
                </div>{/if}
            </div>{/if}{/if}{/if}

      {#if (isUploading || uploadStatus) && uploadStatus}<div class="mb-4">
          <div class="flex items-center justify-between text-sm mb-1">
            <span class="text-bambu-gray capitalize">{uploadStatus.status}</span>
            <span class="text-white">{uploadStatus.progress}%</span>
          </div>
          <div class="w-full bg-bambu-dark-tertiary rounded-full h-2">
            <div
              class={`h-2 rounded-full transition-all ${uploadStatus.status === 'error' ? 'bg-status-error' : uploadStatus.status === 'complete' ? 'bg-status-ok' : 'bg-orange-500'} ${uploadStatus.status === 'uploading' ? 'animate-pulse' : ''}`}
              style={inlineStyles({
                width: `${uploadStatus.progress}%`,
              })}
            ></div>
          </div>
          <p class="text-xs text-bambu-gray mt-1">{uploadStatus.message}</p>
          {#if uploadStatus.error}<p class="text-xs text-red-700 dark:text-red-400 mt-1">
              {uploadStatus.error}
            </p>{/if}
        </div>{/if}

      {#if uploadStatus?.status === 'complete'}<div
          class="bg-bambu-green/10 border border-bambu-green/30 rounded-lg p-3 mb-4"
        >
          <p class="text-sm text-bambu-green font-medium mb-2">
            {$t('printers.firmwareModal.uploadedSuccess')}
          </p>
          <p class="text-xs text-bambu-gray">
            {$t('printers.firmwareModal.applyInstructions')}
          </p>
          <ol class="text-xs text-bambu-gray mt-1 list-decimal list-inside space-y-1">
            <li>{@html $t('printers.firmwareModal.step1')}</li>
            <li>{@html $t('printers.firmwareModal.step2')}</li>
            <li>{@html $t('printers.firmwareModal.step3')}</li>
            <li>{$t('printers.firmwareModal.step4')}</li>
          </ol>
        </div>{/if}

      <div class="flex gap-2 justify-end">
        <Button variant="secondary" onclick={onClose}>
          {uploadStatus?.status === 'complete' ? $t('printers.firmwareModal.done') : $t('common.cancel')}
        </Button>
        {#if prepareInfo?.can_proceed && !isUploading && uploadStatus?.status !== 'complete' && canUpdate}<Button
            onclick={handleStartUpload}
            disabled={uploadMutation.isPending}
          >
            {#if uploadMutation.isPending}
              <Loader2 class="w-4 h-4 animate-spin mr-2" />
              {$t('printers.firmwareModal.starting')}
            {:else}
              <Download class="w-4 h-4 mr-2" />
              {$t('printers.firmwareModal.uploadFirmware')}
            {/if}
          </Button>{/if}
      </div>
    </CardContent>
  </Card>
</div>
