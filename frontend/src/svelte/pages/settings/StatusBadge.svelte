<script lang="ts">
  import { CheckCircle, XCircle, Loader2, SkipForward } from '@lucide/svelte';

  interface StatusBadgeProps {
    status: string | null;
  }

  let { status }: StatusBadgeProps = $props();

  const styles: Record<string, string> = $derived({
    success: 'bg-green-100 dark:bg-green-500/20 text-green-700 dark:text-green-400',
    failed: 'bg-red-100 dark:bg-red-500/20 text-red-700 dark:text-red-400',
    skipped: 'bg-yellow-100 dark:bg-yellow-500/20 text-yellow-700 dark:text-yellow-400',
    running: 'bg-blue-100 dark:bg-blue-500/20 text-blue-700 dark:text-blue-400',
  });

  const icons: Record<string, typeof CheckCircle> = {
    success: CheckCircle,
    failed: XCircle,
    skipped: SkipForward,
    running: Loader2,
  };
  const Icon = $derived(status ? icons[status] : undefined);
</script>

{#if !!status}
  <span
    class={`inline-flex items-center gap-1 px-2 py-0.5 rounded text-xs font-medium ${styles[status] || 'bg-gray-500/20 text-gray-400'}`}
  >
    {#if Icon}<Icon class={status === 'running' ? 'w-3 h-3 animate-spin' : 'w-3 h-3'} />{/if}
    {status.charAt(0).toUpperCase() + status.slice(1)}
  </span>
{/if}
