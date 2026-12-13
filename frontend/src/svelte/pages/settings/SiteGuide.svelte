<script lang="ts">
  import { type NetworkSite } from '../../../api/client';
  import { networkSiteHostname } from '../../../utils/networkSites';
  import CopyCommand from './CopyCommand.svelte';
  import { t } from '../../i18n';

  let { site }: { site: NetworkSite } = $props();

  let printerIp = $state('');

  const hostname = $derived(networkSiteHostname(site, printerIp));

  const forwarding =
    "printf 'net.ipv4.ip_forward = 1\\nnet.ipv6.conf.all.forwarding = 1\\n' | sudo tee /etc/sysctl.d/99-layercove-tailscale.conf >/dev/null\nsudo sysctl -p /etc/sysctl.d/99-layercove-tailscale.conf";
</script>

<details class="rounded-lg border border-bambu-dark-tertiary p-3">
  <summary class="cursor-pointer text-sm font-medium text-white">{$t('networkSites.setupGuide')}</summary>
  <div class="mt-3 space-y-3">
    <p class="text-xs text-amber-400">{$t('networkSites.printWarning')}</p>
    <p class="text-sm text-bambu-gray">{$t('networkSites.prerequisites')}</p>
    <CopyCommand
      label={$t('networkSites.install')}
      command="curl -fsSL https://tailscale.com/install.sh | sh"
    />
    <CopyCommand label={$t('networkSites.join')} command="sudo tailscale up" />
    <CopyCommand label={$t('networkSites.forwarding')} command={forwarding} />
    <CopyCommand
      label={$t('networkSites.advertise')}
      command={`sudo tailscale set --advertise-routes=${site.four_via_six_cidr}`}
    />
    <p class="text-sm text-bambu-gray">
      {$t('networkSites.approve')}{' '}
      <a
        class="text-bambu-green hover:underline"
        href="https://login.tailscale.com/admin/machines"
        target="_blank"
        rel="noreferrer"
      >
        {$t('networkSites.openAdmin')}
      </a>
    </p>
    <div>
      <label for={`network-site-printer-ip-${site.id}`} class="mb-1 block text-sm text-bambu-gray">
        {$t('networkSites.printerIp')}
      </label>
      <input
        id={`network-site-printer-ip-${site.id}`}
        type="text"
        value={printerIp}
        oninput={(event) => (printerIp = event.currentTarget.value)}
        placeholder={site.ipv4_cidr.replace('.0/24', '.87')}
        class="w-full rounded-lg border border-bambu-dark-tertiary bg-bambu-dark px-3 py-2 text-white"
      />
      {#if printerIp && !hostname}<p class="mt-1 text-xs text-red-400">
          {$t('networkSites.invalidPrinterIp')}
        </p>{/if}
    </div>
    {#if hostname}<CopyCommand label={$t('networkSites.magicDns')} command={hostname} />{/if}
    <p class="text-xs text-bambu-gray">{$t('networkSites.discoveryNote')}</p>
  </div>
</details>
