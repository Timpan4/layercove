<script lang="ts">
  import { copyTextToClipboard } from '../../../utils/clipboard';
  import { onMount } from 'svelte';
  import { RefreshCw, Eye, EyeOff, Copy } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import Button from '../../Button.svelte';
  import CodeInput from './CodeInput.svelte';
  import BackupCodesDisplay from './BackupCodesDisplay.svelte';
  import { t } from '../../i18n';
  import { showToast } from '../../toast.svelte';
  import { queryClient, createMutation as mutation } from '../inventory/query.svelte';

  let { onDone, activating = $bindable(false) }: { onDone: () => void; activating?: boolean } = $props();

  let step = $state.raw<'qr' | 'confirm' | 'backup'>('qr');

  let code = $state('');

  let backupCodes = $state.raw<string[]>([]);

  let showSecret = $state(false);

  let setupData = $state.raw<Awaited<ReturnType<typeof api.setupTOTP>>>();
  let setupError = $state<Error>();
  async function setup() {
    setupError = undefined;
    try {
      setupData = await api.setupTOTP();
    } catch (cause) {
      setupError = cause instanceof Error ? cause : new Error($t('common.unknownError'));
    }
  }
  onMount(() => { void setup(); });

  const enableMutation = mutation({
    mutationFn: (c: string) => api.enableTOTP(c),
    onSuccess: (data) => {
      backupCodes = data.backup_codes;
      step = 'backup';
      queryClient.invalidateQueries({ queryKey: ['2fa-status'] });
    },
    onSettled: () => { activating = false; },
    onError: () => showToast($t('settings.twoFa.invalidCode'), 'error'),
  });
</script>

{#if setupError}
  <p role="alert">{setupError.message}</p>
  <Button onclick={setup}>{$t('common.retry')}</Button>
{:else if !setupData}
  <div class="flex items-center justify-center py-8">
    <RefreshCw class="w-6 h-6 animate-spin text-bambu-green" />
  </div>
{:else}
  {#if step === 'qr'}
    <div class="space-y-4">
      <p class="text-bambu-gray-light text-sm">{$t('settings.twoFa.setupInstructions')}</p>
      <div class="flex justify-center">
        <img
          src={`data:image/png;base64,${setupData.qr_code_b64}`}
          alt="TOTP QR Code"
          class="w-48 h-48 rounded-lg"
        />
      </div>
      <div>
        <p class="text-xs text-bambu-gray mb-1">{$t('settings.twoFa.manualEntry')}</p>
        <div class="flex items-center gap-2 bg-bambu-dark-secondary rounded-lg px-3 py-2">
          <code class="text-white text-xs font-mono flex-1 break-all">
            {showSecret ? setupData.secret : '••••••••••••••••'}
          </code>
          <button onclick={() => (showSecret = !showSecret)} class="text-bambu-gray hover:text-white">
            {#if showSecret}<EyeOff class="w-4 h-4" />{:else}<Eye class="w-4 h-4" />{/if}
          </button>
          <button
            onclick={() => {
              if (setupData) void copyTextToClipboard(setupData.secret);
            }}
            class="text-bambu-gray hover:text-white"
          >
            <Copy class="w-4 h-4" />
          </button>
        </div>
      </div>
      <Button variant="primary" class="w-full" onclick={() => (step = 'confirm')}>
        {$t('settings.twoFa.scannedContinue')}
      </Button>
    </div>
  {:else}
    {#if step === 'confirm'}
      <div class="space-y-4">
        <p class="text-bambu-gray-light text-sm">{$t('settings.twoFa.enterCodeToConfirm')}</p>
        <CodeInput
          value={code}
          onChange={(value) => {
            code = value;
          }}
          placeholder="000000"
        />
        <div class="flex gap-3">
          <Button variant="secondary" disabled={activating} onclick={() => (step = 'qr')} class="flex-1">
            {$t('common.back')}
          </Button>
          <Button
            variant="primary"
            class="flex-1"
            disabled={code.length !== 6 || enableMutation.isPending}
            onclick={() => {
              activating = true;
              enableMutation.mutate(code);
            }}
          >
            {enableMutation.isPending ? $t('common.saving') : $t('settings.twoFa.activate')}
          </Button>
        </div>
      </div>
    {:else}
      <div class="space-y-4">
        <h3 class="text-white font-medium">{$t('settings.twoFa.backupCodesTitle')}</h3>
        <BackupCodesDisplay codes={backupCodes} {onDone} />
      </div>
    {/if}
  {/if}
{/if}
