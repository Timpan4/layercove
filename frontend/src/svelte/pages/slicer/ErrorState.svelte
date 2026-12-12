<script lang="ts">
  import { AlertTriangle } from '@lucide/svelte';
  let { message, onBack }: { message: string; onBack: () => void } = $props();
</script>

<div class="flex min-h-[50vh] items-center justify-center p-6">
  <div class="max-w-lg rounded-lg border border-red-500/30 bg-bambu-dark p-6 text-center text-white">
    <AlertTriangle class="mx-auto mb-3 h-8 w-8 text-red-400" />
    <h1 class="text-lg font-semibold">Slicer workbench unavailable</h1>
    <p class="mt-2 text-sm text-bambu-gray-light">{message}</p>
    <button
      type="button"
      onclick={onBack}
      class="mt-5 rounded-md bg-bambu-green px-4 py-2 text-sm font-semibold text-black"
    >
      Return
    </button>
  </div>
</div>
