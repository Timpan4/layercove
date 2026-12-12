<script lang="ts">
  import { backdrop } from './dom';

  import { X, Signal, Cable } from '@lucide/svelte';
  import Card from './Card.svelte';
  import CardContent from './CardContent.svelte';
  import { formatDateOnly } from '../../../utils/date';
  import { getPrinterImage, getWifiStrength } from '../../../utils/printer';
  import { type PrinterInfoModalProps } from './PrinterInfoModalData';
  import CopyButton from './CopyButton.svelte';
  import { t } from '../../i18n';
  import { untrack } from 'svelte';

  let { printer, status, totalPrintHours, onClose }: PrinterInfoModalProps = $props();
  const ipAddress = $derived(printer.ip_address ?? $t('common.unknown'));
  const serialNumber = $derived(printer.serial_number ?? $t('common.unknown'));
  $effect(() => {
    void [onClose];
    return untrack(() => {
      const handleKey = (e: KeyboardEvent) => {
        if (e.key === 'Escape') onClose();
      };
      window.addEventListener('keydown', handleKey);
      return () => window.removeEventListener('keydown', handleKey);
    });
  });
</script>

<div
  tabindex="-1"
  class="fixed inset-0 bg-black/50 flex items-center justify-center z-50 p-4"
  role="dialog"
  aria-modal="true"
  use:backdrop={onClose}
>
  <Card class="w-full max-w-md" onclick={(e: MouseEvent) => e.stopPropagation()}>
    <CardContent>
      <div class="flex items-center justify-between mb-4">
        <h2 class="text-lg font-semibold text-white">
          {printer.name}
        </h2>
        <button onclick={onClose} class="p-1 hover:bg-bambu-dark rounded flex-shrink-0">
          <X class="w-5 h-5 text-bambu-gray" />
        </button>
      </div>

      <div class="flex justify-center mb-4">
        <img
          src={getPrinterImage(printer.model)}
          alt={printer.model ?? printer.name}
          class="h-24 object-contain"
        />
      </div>

      <div class="space-y-0">
        <div
          class="flex items-center justify-between gap-4 py-2.5 border-b border-bambu-dark-tertiary last:border-0"
        >
          <span class="text-sm text-bambu-gray whitespace-nowrap">{$t('printers.model')}</span><span
            class="text-sm text-white text-right"
          >
            {printer.model ?? '—'}
          </span>
        </div>
        <div
          class="flex items-center justify-between gap-4 py-2.5 border-b border-bambu-dark-tertiary last:border-0"
        >
          <span class="text-sm text-bambu-gray whitespace-nowrap">{$t('common.status')}</span><span
            class="text-sm text-white text-right"
          >
            <span
              class={`inline-flex items-center gap-1.5 px-2 py-0.5 rounded-full text-xs font-medium ${status?.connected ? 'bg-bambu-green/20 text-bambu-green' : 'bg-red-100 dark:bg-red-500/20 text-red-700 dark:text-red-400'}`}
            >
              <span class={`w-1.5 h-1.5 rounded-full ${status?.connected ? 'bg-bambu-green' : 'bg-red-400'}`}
              ></span>
              {status?.connected ? $t('printers.status.available') : $t('printers.status.offline')}
            </span>
          </span>
        </div>
        {#if status?.state}{@const stateMap = {
            IDLE: 'printers.status.idle',
            RUNNING: 'printers.status.printing',
            PAUSE: 'printers.status.paused',
            FINISH: 'printers.status.finished',
            FAILED: 'printers.status.error',
          } as Record<string, string>}
          <div
            class="flex items-center justify-between gap-4 py-2.5 border-b border-bambu-dark-tertiary last:border-0"
          >
            <span class="text-sm text-bambu-gray whitespace-nowrap">{$t('printers.state')}</span><span
              class="text-sm text-white text-right"
            >
              {$t(stateMap[status.state] ?? 'printers.status.unknown')}
            </span>
          </div>{/if}
        <div
          class="flex items-center justify-between gap-4 py-2.5 border-b border-bambu-dark-tertiary last:border-0"
        >
          <span class="text-sm text-bambu-gray whitespace-nowrap">{$t('printers.ipAddress')}</span><span
            class="text-sm text-white text-right"
          >
            <span class="flex items-center">
              <span class="font-mono">{ipAddress}</span>
              {#if printer.ip_address}<CopyButton value={printer.ip_address} />{/if}
            </span>
          </span>
        </div>
        <div
          class="flex items-center justify-between gap-4 py-2.5 border-b border-bambu-dark-tertiary last:border-0"
        >
          <span class="text-sm text-bambu-gray whitespace-nowrap">{$t('printers.serialNumber')}</span><span
            class="text-sm text-white text-right"
          >
            <span class="flex items-center">
              <span class="font-mono truncate">{serialNumber}</span>
              {#if printer.serial_number}<CopyButton value={printer.serial_number} />{/if}
            </span>
          </span>
        </div>
        {#if status?.wired_network}<div
            class="flex items-center justify-between gap-4 py-2.5 border-b border-bambu-dark-tertiary last:border-0"
          >
            <span class="text-sm text-bambu-gray whitespace-nowrap">
              {$t('printers.networkLabel', 'Network')}
            </span><span class="text-sm text-white text-right">
              <span class="flex items-center gap-2">
                <Cable class="w-4 h-4 text-bambu-green" />
                <span class="text-bambu-green">{$t('printers.connection.ethernet', 'Ethernet')}</span>
              </span>
            </span>
          </div>{:else}{#if status?.wifi_signal != null}{@const wifi = getWifiStrength(status.wifi_signal)}
            <div
              class="flex items-center justify-between gap-4 py-2.5 border-b border-bambu-dark-tertiary last:border-0"
            >
              <span class="text-sm text-bambu-gray whitespace-nowrap">
                {$t('printers.wifiSignalLabel')}
              </span><span class="text-sm text-white text-right">
                <span class="flex items-center gap-2">
                  <Signal class={`w-4 h-4 ${wifi.color}`} />
                  <span class={wifi.color}>{$t(wifi.labelKey)}</span>
                  <span class="text-bambu-gray text-xs">({status.wifi_signal} dBm)</span>
                </span>
              </span>
            </div>{/if}{/if}
        <div
          class="flex items-center justify-between gap-4 py-2.5 border-b border-bambu-dark-tertiary last:border-0"
        >
          <span class="text-sm text-bambu-gray whitespace-nowrap">{$t('printers.firmware')}</span><span
            class="text-sm text-white text-right"
          >
            {status?.firmware_version ?? '—'}
          </span>
        </div>
        {#if status?.developer_mode != null}<div
            class="flex items-center justify-between gap-4 py-2.5 border-b border-bambu-dark-tertiary last:border-0"
          >
            <span class="text-sm text-bambu-gray whitespace-nowrap">{$t('printers.developerMode')}</span><span
              class="text-sm text-white text-right"
            >
              <span
                class={`inline-flex items-center px-2 py-0.5 rounded-full text-xs font-medium ${status.developer_mode ? 'bg-bambu-green/20 text-bambu-green' : 'bg-bambu-dark-tertiary text-bambu-gray'}`}
              >
                {status.developer_mode ? $t('printers.enabled') : $t('printers.disabled')}
              </span>
            </span>
          </div>{/if}
        <div
          class="flex items-center justify-between gap-4 py-2.5 border-b border-bambu-dark-tertiary last:border-0"
        >
          <span class="text-sm text-bambu-gray whitespace-nowrap">{$t('printers.nozzleCount')}</span><span
            class="text-sm text-white text-right"
          >
            {printer.nozzle_count}
          </span>
        </div>
        <div
          class="flex items-center justify-between gap-4 py-2.5 border-b border-bambu-dark-tertiary last:border-0"
        >
          <span class="text-sm text-bambu-gray whitespace-nowrap">{$t('printers.autoArchive')}</span><span
            class="text-sm text-white text-right"
          >
            <span
              class={`inline-flex items-center px-2 py-0.5 rounded-full text-xs font-medium ${printer.auto_archive ? 'bg-bambu-green/20 text-bambu-green' : 'bg-bambu-dark-tertiary text-bambu-gray'}`}
            >
              {printer.auto_archive ? $t('printers.enabled') : $t('printers.disabled')}
            </span>
          </span>
        </div>
        {#if totalPrintHours != null && totalPrintHours > 0}<div
            class="flex items-center justify-between gap-4 py-2.5 border-b border-bambu-dark-tertiary last:border-0"
          >
            <span class="text-sm text-bambu-gray whitespace-nowrap">
              {$t('printers.totalPrintHours')}
            </span><span class="text-sm text-white text-right">{`${Math.round(totalPrintHours)}h`}</span>
          </div>{/if}
        {#if printer.location}<div
            class="flex items-center justify-between gap-4 py-2.5 border-b border-bambu-dark-tertiary last:border-0"
          >
            <span class="text-sm text-bambu-gray whitespace-nowrap">{$t('printers.sort.location')}</span><span
              class="text-sm text-white text-right"
            >
              {printer.location}
            </span>
          </div>{/if}
        <div
          class="flex items-center justify-between gap-4 py-2.5 border-b border-bambu-dark-tertiary last:border-0"
        >
          <span class="text-sm text-bambu-gray whitespace-nowrap">{$t('printers.addedOn')}</span><span
            class="text-sm text-white text-right"
          >
            {formatDateOnly(printer.created_at)}
          </span>
        </div>
      </div>
    </CardContent>
  </Card>
</div>
