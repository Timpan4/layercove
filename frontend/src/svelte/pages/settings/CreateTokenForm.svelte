<script lang="ts">
  import { Plus } from '@lucide/svelte';
  import { api, type LongLivedCameraToken } from '../../../api/client';
  import { t } from '../../i18n';
  import { showToast } from '../../toast.svelte';

  const DEFAULT_LIFETIME_DAYS = 90;

  const MAX_LIFETIME_DAYS = 365;

  interface CreateTokenFormProps {
    onCreated: (token: LongLivedCameraToken) => void;
  }

  let { onCreated }: CreateTokenFormProps = $props();

  let name = $state('');

  let days = $state<number>(DEFAULT_LIFETIME_DAYS);

  let submitting = $state(false);

  const handleSubmit = async (e: SubmitEvent) => {
    e.preventDefault();
    if (!name.trim()) return;
    submitting = true;
    try {
      const created = await api.createLongLivedCameraToken({
        name: name.trim(),
        expires_in_days: days,
      });
      onCreated(created);
      name = '';
      days = DEFAULT_LIFETIME_DAYS;
      showToast($t('cameraTokens.toast.created', 'Token created'));
    } catch (err) {
      showToast(
        err instanceof Error ? err.message : $t('cameraTokens.toast.createFailed', 'Failed to create token'),
        'error',
      );
    } finally {
      submitting = false;
    }
  };
</script>

<form
  onsubmit={handleSubmit}
  class="bg-bambu-dark-secondary rounded-lg p-4 mb-6 border border-bambu-dark-tertiary"
>
  <h3 class="text-base font-semibold text-white mb-3">
    {$t('cameraTokens.create.title', 'Create new token')}
  </h3>
  <div class="grid gap-3 md:grid-cols-[1fr_140px_auto]">
    <input
      type="text"
      maxlength={100}
      required
      value={name}
      oninput={(e) => (name = e.currentTarget.value)}
      placeholder={$t('cameraTokens.create.namePlaceholder', 'e.g. Home Assistant')}
      class="px-3 py-2 bg-bambu-dark rounded-md text-white border border-bambu-dark-tertiary focus:border-bambu-green focus:outline-none"
      aria-label={$t('cameraTokens.create.nameLabel', 'Token name')}
    />
    <input
      type="number"
      min={1}
      max={MAX_LIFETIME_DAYS}
      required
      value={days}
      oninput={(e) => {
        const next = Number(e.currentTarget.value);
        // Clamp client-side too — backend will also enforce, but a clear
        // hard cap in the input matches the policy and avoids confusing
        // 400s on submit.
        days = Math.min(Math.max(next, 1), MAX_LIFETIME_DAYS);
      }}
      class="px-3 py-2 bg-bambu-dark rounded-md text-white border border-bambu-dark-tertiary focus:border-bambu-green focus:outline-none"
      aria-label={$t('cameraTokens.create.daysLabel', 'Days until expiry')}
    />
    <button
      type="submit"
      disabled={submitting || !name.trim()}
      class="flex items-center gap-2 px-4 py-2 bg-bambu-green text-white rounded-md hover:bg-bambu-green/90 disabled:opacity-50 disabled:cursor-not-allowed"
    >
      <Plus class="w-4 h-4" />
      {$t('cameraTokens.create.submit', 'Create')}
    </button>
  </div>
  <p class="text-xs text-bambu-gray mt-2">
    {$t(
      'cameraTokens.create.hint',
      'Maximum lifetime is 365 days. The token value is shown only once on creation — copy it now.',
    )}
  </p>
</form>
