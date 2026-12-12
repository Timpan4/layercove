<script lang="ts">
  import { Globe2, Pencil, Plus, Trash2 } from '@lucide/svelte';
  import { api, type NetworkSiteInput } from '../../../api/client';
  import Button from '../../Button.svelte';
  import Card from './Card.svelte';
  import CardContent from './CardContent.svelte';
  import CardHeader from './CardHeader.svelte';
  import CopyCommand from './CopyCommand.svelte';
  import SiteGuide from './SiteGuide.svelte';
  import { t } from '../../i18n';
  import { showToast } from '../../toast.svelte';
  import { auth, hasPermission } from '../../auth.svelte';
  import { queryClient, createQuery, createMutation as mutation } from '../inventory/query.svelte';

  const emptySite: NetworkSiteInput = { name: '', site_number: 1, ipv4_cidr: '' };

  const authEnabled = $derived(auth.authEnabled);

  let form = $state.raw<NetworkSiteInput>(emptySite);

  const canCreate = $derived(!authEnabled || hasPermission('printers:create'));

  const canUpdate = $derived(!authEnabled || hasPermission('printers:update'));

  const canDelete = $derived(!authEnabled || hasPermission('printers:delete'));

  const visible = $derived(canCreate || canUpdate || canDelete);

  const sitesRequest = createQuery(() => ({
    queryKey: ['networkSites'],
    queryFn: api.getNetworkSites,
    enabled: visible,
  }));
  const { data: sites = [], isLoading } = $derived(sitesRequest.current);

  const refresh = () => {
    queryClient.invalidateQueries({ queryKey: ['networkSites'] });
    queryClient.invalidateQueries({ queryKey: ['printers'] });
  };

  const createSite = mutation({
    mutationFn: api.createNetworkSite,
    onSuccess: () => {
      form = emptySite;
      refresh();
      showToast($t('networkSites.created'), 'success');
    },
    onError: (error: Error) => showToast(error.message, 'error'),
  });

  const updateSite = mutation({
    mutationFn: ({ id, data }: { id: number; data: Partial<NetworkSiteInput> }) =>
      api.updateNetworkSite(id, data),
    onSuccess: () => refresh(),
    onError: (error: Error) => showToast(error.message, 'error'),
  });

  const deleteSite = mutation({
    mutationFn: api.deleteNetworkSite,
    onSuccess: () => refresh(),
    onError: (error: Error) => showToast(error.message, 'error'),
  });
</script>

{#if !!visible}
  <Card id="card-network-sites">
    <CardHeader>
      <h2 class="flex items-center gap-2 text-lg font-semibold text-white">
        <Globe2 class="h-5 w-5 text-bambu-green" />
        {$t('networkSites.title')}
      </h2>
    </CardHeader>
    <CardContent className="space-y-4">
      <p class="text-sm text-bambu-gray">{$t('networkSites.description')}</p>
      {#if canCreate}<form
          class="grid grid-cols-1 gap-2 md:grid-cols-[1fr_7rem_1fr_auto]"
          onsubmit={(event) => {
            event.preventDefault();
            createSite.mutate({ ...form, name: form.name.trim(), ipv4_cidr: form.ipv4_cidr.trim() });
          }}
        >
          <input
            aria-label={$t('networkSites.name')}
            required
            maxlength={100}
            value={form.name}
            oninput={(event) => (form = { ...form, name: event.currentTarget.value })}
            placeholder={$t('networkSites.namePlaceholder')}
            class="rounded-lg border border-bambu-dark-tertiary bg-bambu-dark px-3 py-2 text-white"
          />
          <input
            aria-label={$t('networkSites.siteNumber')}
            required
            type="number"
            min={1}
            max={65535}
            value={form.site_number}
            oninput={(event) => (form = { ...form, site_number: Number(event.currentTarget.value) })}
            class="rounded-lg border border-bambu-dark-tertiary bg-bambu-dark px-3 py-2 text-white"
          />
          <input
            aria-label={$t('networkSites.subnet')}
            required
            value={form.ipv4_cidr}
            oninput={(event) => (form = { ...form, ipv4_cidr: event.currentTarget.value })}
            placeholder="192.168.1.0/24"
            class="rounded-lg border border-bambu-dark-tertiary bg-bambu-dark px-3 py-2 text-white"
          />
          <Button type="submit" disabled={createSite.isPending}>
            <Plus class="h-4 w-4" />{$t('common.add')}
          </Button>
        </form>{/if}
      {#if sitesRequest.current.isError && !sitesRequest.current.data}
  <div role="alert" class="p-3 text-sm">
    {sitesRequest.current.error.message}
    <button class="ml-2 underline" onclick={() => sitesRequest.current.refetch()}>{$t('common.retry')}</button>
  </div>
{:else if isLoading}<p class="text-sm text-bambu-gray">
          {$t('common.loading')}
        </p>{:else}{#if sites.length === 0}<p class="text-sm text-bambu-gray">
            {$t('networkSites.empty')}
          </p>{:else}<div class="space-y-3">
            {#each sites as site (site.id)}
              <div class="space-y-3 rounded-lg border border-bambu-dark-tertiary p-3">
                <div class="flex flex-wrap items-start justify-between gap-2">
                  <div>
                    <p class="font-medium text-white">{site.name}</p>
                    <p class="text-xs text-bambu-gray">
                      {$t('networkSites.siteSummary', {
                        number: site.site_number,
                        subnet: site.ipv4_cidr,
                        count: site.printer_count,
                      })}
                    </p>
                  </div>
                  <div class="flex gap-1">
                    {#if canUpdate}<button
                        type="button"
                        class="rounded p-2 text-bambu-gray hover:text-white"
                        aria-label={site.printer_count ? $t('networkSites.rename') : $t('common.edit')}
                        onclick={() => {
                          const name = window.prompt($t('networkSites.renamePrompt'), site.name)?.trim();
                          if (!name) return;
                          const data: Partial<NetworkSiteInput> = { name };
                          if (site.printer_count === 0) {
                            const siteNumber = window.prompt(
                              $t('networkSites.siteNumber'),
                              String(site.site_number),
                            );
                            if (siteNumber === null) return;
                            const subnet = window.prompt($t('networkSites.subnet'), site.ipv4_cidr)?.trim();
                            if (!subnet) return;
                            data.site_number = Number(siteNumber);
                            data.ipv4_cidr = subnet;
                          }
                          updateSite.mutate({ id: site.id, data });
                        }}
                      >
                        <Pencil class="h-4 w-4" />
                      </button>{/if}
                    {#if canDelete}<button
                        type="button"
                        disabled={site.printer_count > 0}
                        class="rounded p-2 text-bambu-gray hover:text-red-400 disabled:opacity-40"
                        aria-label={$t('common.delete')}
                        onclick={() => {
                          if (window.confirm($t('networkSites.deleteConfirm', { name: site.name })))
                            deleteSite.mutate(site.id);
                        }}
                      >
                        <Trash2 class="h-4 w-4" />
                      </button>{/if}
                  </div>
                </div>
                <div class="grid gap-2 sm:grid-cols-2">
                  <CopyCommand label={$t('networkSites.subnet')} command={site.ipv4_cidr} />
                  <CopyCommand label="4via6" command={site.four_via_six_cidr} />
                </div>
                <SiteGuide {site} />
              </div>
            {/each}
          </div>{/if}{/if}
    </CardContent>
  </Card>
{/if}
