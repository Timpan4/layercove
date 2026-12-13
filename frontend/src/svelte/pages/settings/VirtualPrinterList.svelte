<script lang="ts">
  import {
    Loader2,
    Plus,
    Printer,
    ExternalLink,
    AlertTriangle,
    Info,
    FileText,
    ShieldCheck,
    Copy,
    Check,
    Download,
  } from '@lucide/svelte';
  import { multiVirtualPrinterApi, virtualPrinterApi } from '../../../api/client';
  import { copyTextToClipboard, downloadTextFile } from '../../../utils/clipboard';
  import Card from './Card.svelte';
  import CardContent from './CardContent.svelte';
  import Button from '../../Button.svelte';
  import Toggle from './Toggle.svelte';
  import VirtualPrinterCard from './VirtualPrinterCard.svelte';
  import VirtualPrinterAddDialog from './VirtualPrinterAddDialog.svelte';
  import { t } from '../../i18n';
  import { showToast } from '../../toast.svelte';
  import { queryClient, createQuery, createMutation as mutation } from '../inventory/query.svelte';

  let showAddDialog = $state(false);

  const dataRequest = createQuery(() => ({
    queryKey: ['virtual-printers'],
    queryFn: multiVirtualPrinterApi.list,
    refetchInterval: 10000,
  }));
  const { data, isLoading } = $derived(dataRequest.current);

  const globalSettingsRequest = createQuery(() => ({
    queryKey: ['virtual-printer-settings'],
    queryFn: virtualPrinterApi.getSettings,
  }));
  const { data: globalSettings } = $derived(globalSettingsRequest.current);

  const archiveNameSourceMutation = mutation({
    mutationFn: (source: 'metadata' | 'filename') =>
      virtualPrinterApi.updateSettings({ archive_name_source: source }),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['virtual-printer-settings'] });
      showToast($t('virtualPrinter.toast.updated'));
    },
    onError: (error: Error) => {
      showToast(error.message || $t('virtualPrinter.toast.failedToUpdate'), 'error');
    },
  });

  const useFilename = $derived(globalSettings?.archive_name_source === 'filename');

  // Shared CA certificate — the slicer imports it once to trust every VP's
  // TLS connection. Generated on demand by the backend, never changes.
  const caCertRequest = createQuery(() => ({
    queryKey: ['vp-ca-certificate'],
    queryFn: multiVirtualPrinterApi.getCaCertificate,
    staleTime: Infinity,
  }));
  const { data: caCert } = $derived(caCertRequest.current);

  let caCopied = $state(false);

  const handleCopyCert = async () => {
    if (!caCert) return;
    const ok = await copyTextToClipboard(caCert.pem);
    if (ok) {
      caCopied = true;
      showToast($t('virtualPrinter.caCert.copied'));
      setTimeout(() => (caCopied = false), 2000);
    } else {
      showToast($t('virtualPrinter.toast.copyFailed'), 'error');
    }
  };

  const handleDownloadCert = () => {
    if (!caCert) return;
    downloadTextFile(caCert.pem, 'bambuddy-virtual-printer-ca.crt', 'application/x-pem-file');
  };

  const printers = $derived(data?.printers || []);

  const models = $derived(data?.models || {});
</script>

{#if dataRequest.current.isError && !dataRequest.current.data}
  <div role="alert" class="p-3 text-sm">
    {dataRequest.current.error.message}
    <button class="ml-2 underline" onclick={() => dataRequest.current.refetch()}>{$t('common.retry')}</button>
  </div>
{:else if isLoading}
  <Card>
    <CardContent className="py-8 flex justify-center">
      <Loader2 class="w-6 h-6 animate-spin text-bambu-green" />
    </CardContent>
  </Card>
{:else}
  <div class="space-y-4">
    <!-- Top row - Setup Required (1 col) + How it works (2 cols) -->
    <div class="grid grid-cols-1 lg:grid-cols-3 gap-4 items-stretch">
      <Card className="border-l-4 border-l-yellow-500">
        <CardContent className="py-3 px-4">
          <div class="flex items-start gap-2">
            <AlertTriangle class="w-4 h-4 text-yellow-500 flex-shrink-0 mt-0.5" />
            <div class="text-xs">
              <p class="text-white font-medium">{$t('virtualPrinter.setupRequired.title')}</p>
              <p class="text-bambu-gray mt-1">{$t('virtualPrinter.setupRequired.description')}</p>
              <a
                href="https://wiki.bambuddy.cool/features/virtual-printer/"
                target="_blank"
                rel="noopener noreferrer"
                class="inline-flex items-center gap-1.5 mt-2 px-3 py-1.5 bg-yellow-100 dark:bg-yellow-500/20 border border-yellow-500/50 rounded text-yellow-700 dark:text-yellow-400 hover:bg-yellow-500/30 transition-colors text-xs"
              >
                <ExternalLink class="w-3 h-3" />
                {$t('virtualPrinter.setupRequired.readGuide')}
              </a>
            </div>
          </div>
        </CardContent>
      </Card>

      <Card className="lg:col-span-2">
        <CardContent className="py-3 px-4">
          <div class="flex items-start gap-2">
            <Info class="w-4 h-4 text-blue-600 dark:text-blue-400 flex-shrink-0 mt-0.5" />
            <div class="text-xs text-bambu-gray">
              <p class="text-white font-medium mb-1">{$t('virtualPrinter.howItWorks.title')}</p>
              <ul class="space-y-1 list-disc list-inside">
                <li>{$t('virtualPrinter.howItWorks.step1')}</li>
                <li>{$t('virtualPrinter.howItWorks.step2')}</li>
                <li>{$t('virtualPrinter.howItWorks.step3')}</li>
              </ul>
            </div>
          </div>
        </CardContent>
      </Card>
    </div>

    <!-- Global VP behavior settings — two side-by-side cards, not full width -->
    <div class="grid grid-cols-1 lg:grid-cols-2 gap-4 items-stretch">
      <!-- Slicer CA certificate — shared by every VP, imported into the
            slicer's trust store once instead of fetching it from the CLI. -->
      <Card>
        <CardContent className="py-3 px-4">
          <div class="flex items-start gap-3">
            <ShieldCheck class="w-4 h-4 text-bambu-green flex-shrink-0 mt-1" />
            <div class="flex-1 min-w-0">
              <div class="flex items-center justify-between gap-3">
                <p class="text-sm text-white font-medium">
                  {$t('virtualPrinter.caCert.title')}
                </p>
                <div class="flex items-center gap-2 flex-shrink-0">
                  <button
                    onclick={handleCopyCert}
                    disabled={!caCert}
                    class="inline-flex items-center gap-1.5 px-2.5 py-1 text-xs rounded bg-bambu-dark-secondary border border-bambu-dark-tertiary text-white hover:border-bambu-gray disabled:opacity-50 transition-colors"
                  >
                    {#if caCopied}<Check class="w-3.5 h-3.5 text-bambu-green" />{:else}<Copy
                        class="w-3.5 h-3.5"
                      />{/if}
                    {caCopied ? $t('virtualPrinter.caCert.copied') : $t('virtualPrinter.caCert.copy')}
                  </button>
                  <button
                    onclick={handleDownloadCert}
                    disabled={!caCert}
                    class="inline-flex items-center gap-1.5 px-2.5 py-1 text-xs rounded bg-bambu-dark-secondary border border-bambu-dark-tertiary text-white hover:border-bambu-gray disabled:opacity-50 transition-colors"
                  >
                    <Download class="w-3.5 h-3.5" />
                    {$t('virtualPrinter.caCert.download')}
                  </button>
                </div>
              </div>
              <p class="text-xs text-bambu-gray mt-1">
                {$t('virtualPrinter.caCert.description')}
              </p>
              {#if caCert}<p
                  class="text-[10px] text-bambu-gray font-mono mt-1 truncate"
                  title={caCert.fingerprint_sha256}
                >
                  {$t('virtualPrinter.caCert.fingerprint')}: {caCert.fingerprint_sha256}
                </p>{/if}
            </div>
          </div>
        </CardContent>
      </Card>

      <!-- Archive name source -->
      <Card>
        <CardContent className="py-3 px-4">
          <div class="flex items-start gap-3">
            <FileText class="w-4 h-4 text-bambu-green flex-shrink-0 mt-1" />
            <div class="flex-1 min-w-0">
              <div class="flex items-center justify-between gap-3">
                <p class="text-sm text-white font-medium">
                  {$t('virtualPrinter.archiveNameSource.title')}
                </p>
                <div class="flex items-center gap-2 flex-shrink-0">
                  <span class={`text-xs ${useFilename ? 'text-bambu-gray' : 'text-white'}`}>
                    {$t('virtualPrinter.archiveNameSource.metadata')}
                  </span>
                  <Toggle
                    ariaLabel={$t('virtualPrinter.archiveNameSource.title')}
              checked={useFilename}
                    onChange={(checked) =>
                      archiveNameSourceMutation.mutate(checked ? 'filename' : 'metadata')}
                    disabled={archiveNameSourceMutation.isPending}
                  />
                  <span class={`text-xs ${useFilename ? 'text-white' : 'text-bambu-gray'}`}>
                    {$t('virtualPrinter.archiveNameSource.filename')}
                  </span>
                </div>
              </div>
              <p class="text-xs text-bambu-gray mt-1">
                {$t('virtualPrinter.archiveNameSource.description')}
              </p>
            </div>
          </div>
        </CardContent>
      </Card>
    </div>

    <!-- Header with add button -->
    <div class="flex items-center justify-between">
      <div class="flex items-center gap-2">
        <Printer class="w-5 h-5 text-bambu-green" />
        <h2 class="text-lg font-semibold text-white">{$t('virtualPrinter.list.title')}</h2>
        <span class="text-sm text-bambu-gray">({printers.length})</span>
      </div>
      <Button variant="primary" onclick={() => (showAddDialog = true)}>
        <Plus class="w-4 h-4 mr-1" />
        {$t('virtualPrinter.list.add')}
      </Button>
    </div>

    <!-- Printer cards - 3 column grid -->
    {#if printers.length === 0}<Card>
        <CardContent className="py-8 text-center">
          <Printer class="w-12 h-12 text-bambu-gray mx-auto mb-3" />
          <p class="text-bambu-gray mb-4">{$t('virtualPrinter.list.empty')}</p>
          <Button variant="primary" onclick={() => (showAddDialog = true)}>
            <Plus class="w-4 h-4 mr-1" />
            {$t('virtualPrinter.list.addFirst')}
          </Button>
        </CardContent>
      </Card>{:else}<div class="grid grid-cols-1 md:grid-cols-2 xl:grid-cols-3 gap-4 items-start">
        {#each printers as printer (printer.id)}
          <VirtualPrinterCard {printer} {models} />
        {/each}
      </div>{/if}

    {#if showAddDialog}<VirtualPrinterAddDialog onClose={() => (showAddDialog = false)} />{/if}
  </div>
{/if}
