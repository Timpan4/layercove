<script lang="ts">
  import { Loader2, AlertTriangle, Info } from '@lucide/svelte';
  import { spoolbuddyApi, type SpoolBuddyDevice } from '../../../api/client';
  import Card from './Card.svelte';
  import CardContent from './CardContent.svelte';
  import ConfirmModal from './ConfirmModal.svelte';
  import DeviceCard from './DeviceCard.svelte';
  import { t } from '../../i18n';
  import { showToast } from '../../toast.svelte';
  import { queryClient, createQuery, createMutation as mutation } from '../inventory/query.svelte';

  let pendingDelete = $state.raw<SpoolBuddyDevice | null>(null);

  const devicesRequest = createQuery(() => ({
    queryKey: ['spoolbuddy-devices'],
    queryFn: () => spoolbuddyApi.getDevices(),
    refetchInterval: 15000,
  }));
  const { data: devices = [], isLoading } = $derived(devicesRequest.current);

  const deleteMutation = mutation({
    mutationFn: (deviceId: string) => spoolbuddyApi.deleteDevice(deviceId),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['spoolbuddy-devices'] });
      showToast($t('settings.spoolbuddy.unregisterSuccess'), 'success');
      pendingDelete = null;
    },
    onError: (err: Error) => {
      showToast(err.message || $t('settings.spoolbuddy.unregisterError'), 'error');
    },
  });

  const hasDuplicates = $derived(devices.length > 1);
</script>

{#if devicesRequest.current.isError && !devicesRequest.current.data}
  <div role="alert" class="p-3 text-sm">
    {devicesRequest.current.error.message}
    <button class="ml-2 underline" onclick={() => devicesRequest.current.refetch()}>{$t('common.retry')}</button>
  </div>
{:else if isLoading}
  <Card>
    <CardContent className="py-8 flex justify-center">
      <Loader2 class="w-6 h-6 animate-spin text-bambu-green" />
    </CardContent>
  </Card>
{:else}
  <div class="space-y-4">
    <Card>
      <CardContent className="py-3 px-4">
        <div class="flex items-start gap-2 text-xs">
          <Info class="w-4 h-4 text-blue-400 flex-shrink-0 mt-0.5" />
          <div class="text-bambu-gray">
            <p class="text-white font-medium mb-1">{$t('settings.spoolbuddy.infoTitle')}</p>
            <p>{$t('settings.spoolbuddy.infoBody')}</p>
          </div>
        </div>
      </CardContent>
    </Card>

    {#if hasDuplicates}<Card className="border-l-4 border-l-yellow-500">
        <CardContent className="py-3 px-4">
          <div class="flex items-start gap-2 text-xs">
            <AlertTriangle class="w-4 h-4 text-yellow-500 flex-shrink-0 mt-0.5" />
            <div class="text-bambu-gray">
              <p class="text-white font-medium mb-1">
                {$t('settings.spoolbuddy.duplicatesTitle', { count: devices.length })}
              </p>
              <p>{$t('settings.spoolbuddy.duplicatesBody')}</p>
            </div>
          </div>
        </CardContent>
      </Card>{/if}

    {#if devices.length === 0}<Card>
        <CardContent className="py-8 text-center text-bambu-gray text-sm">
          {$t('settings.spoolbuddy.empty')}
        </CardContent>
      </Card>{:else}<div class="space-y-3">
        {#each devices as device (device.id)}
          <DeviceCard
            {device}
            onUnregister={(value) => {
              pendingDelete = value;
            }}
            isDeleting={deleteMutation.isPending && deleteMutation.variables === device.device_id}
          />
        {/each}
      </div>{/if}

    {#if pendingDelete}<ConfirmModal
        variant="danger"
        title={$t('settings.spoolbuddy.confirmTitle')}
        message={$t('settings.spoolbuddy.confirmBody', {
          hostname: pendingDelete.hostname,
          deviceId: pendingDelete.device_id,
        })}
        confirmText={$t('settings.spoolbuddy.unregister')}
        isLoading={deleteMutation.isPending}
        onConfirm={() => pendingDelete && deleteMutation.mutate(pendingDelete.device_id)}
        onCancel={() => (pendingDelete = null)}
      />{/if}
  </div>
{/if}
