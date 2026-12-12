<script lang="ts">
  import { Key, LoaderCircle, X } from '@lucide/svelte';
  import { api } from '../api/client';
  import { auth } from './auth.svelte';
  import { showToast } from './toast.svelte';
  import { t } from './i18n';
  import Button from './Button.svelte';
  import Modal from './Modal.svelte';

  let { close }: { close: () => void } = $props();
  let passwords = $state({ currentPassword: '', newPassword: '', confirmPassword: '' });
  let saving = $state(false);
  let mismatch = $derived(passwords.newPassword !== passwords.confirmPassword);
  const fields = ['currentPassword', 'newPassword', 'confirmPassword'] as const;

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (saving || mismatch || passwords.newPassword.length < 6 || !passwords.currentPassword) return;
    saving = true;
    try {
      await api.changePassword(passwords.currentPassword, passwords.newPassword);
      showToast($t('changePassword.success'));
      close();
    } catch (error) {
      showToast(error instanceof Error ? error.message : $t('changePassword.failed'), 'error');
    } finally {
      saving = false;
    }
  }
</script>

<Modal {close} label={$t('changePassword.title')}>
  <div class="px-6 py-4 border-b border-bambu-dark-tertiary flex items-center justify-between">
    <div class="flex items-center gap-2">
      <Key class="w-5 h-5 text-bambu-green" />
      <h2 class="text-lg font-semibold text-white">{$t('changePassword.title')}</h2>
    </div>
    <Button variant="ghost" size="sm" onclick={close} aria-label={$t('common.close')}>
      <X class="w-5 h-5" />
    </Button>
  </div>
  <form class="p-6" onsubmit={submit}>
    <div class="space-y-4">
      <input
        type="text"
        name="username"
        autocomplete="username"
        value={auth.user?.username ?? ''}
        readonly
        hidden
        aria-hidden="true"
        tabindex="-1"
      />
      {#each fields as field (field)}
        {@const invalid = field === 'confirmPassword' && !!passwords.confirmPassword && mismatch}
        <div>
          <label for={'change-password-' + field} class="block text-sm font-medium text-white mb-2">
            {$t('changePassword.' + field)}
          </label>
          <input
            type="password"
            id={'change-password-' + field}
            required
            bind:value={passwords[field]}
            class={[
              'w-full px-4 py-3 bg-bambu-dark-secondary border rounded-lg text-white placeholder-bambu-gray focus:outline-none focus:ring-2 focus:ring-bambu-green/50 focus:border-bambu-green transition-colors',
              invalid ? 'border-red-500' : 'border-bambu-dark-tertiary',
            ]}
            aria-invalid={invalid}
            placeholder={$t('changePassword.' + field + 'Placeholder')}
            autocomplete={field === 'currentPassword' ? 'current-password' : 'new-password'}
            minlength={field === 'currentPassword' ? undefined : 6}
          />
          {#if invalid}<p class="text-red-700 dark:text-red-400 text-xs mt-1">
              {$t('changePassword.passwordsDoNotMatch')}
            </p>{/if}
        </div>
      {/each}
    </div>
    <div class="mt-6 flex justify-end gap-3">
      <Button variant="secondary" onclick={close}>{$t('common.cancel')}</Button>
      <Button
        type="submit"
        disabled={saving || !passwords.currentPassword || mismatch || passwords.newPassword.length < 6}
      >
        {#if saving}<LoaderCircle class="w-4 h-4 animate-spin" />{$t('changePassword.changing')}
        {:else}<Key class="w-4 h-4" />{$t('changePassword.title')}{/if}
      </Button>
    </div>
  </form>
</Modal>
