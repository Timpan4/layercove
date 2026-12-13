<script lang="ts">
  import { ArrowUp } from '@lucide/svelte';
  import { onMount } from 'svelte';
  let isVisible = $state(false);
  onMount(() => {
    const toggleVisibility = () => {
      isVisible = window.scrollY > 300;
    };
    toggleVisibility();
    window.addEventListener('scroll', toggleVisibility);
    return () => window.removeEventListener('scroll', toggleVisibility);
  });
  const scrollToTop = () => {
    window.scrollTo({ top: 0, behavior: 'smooth' });
  };
</script>

{#if !isVisible}{:else}
  <button
    onclick={scrollToTop}
    class="fixed bottom-6 right-6 p-3 bg-bambu-green hover:bg-bambu-green-light text-white rounded-full shadow-lg shadow-bambu-green/25 transition-all z-40"
    aria-label="Scroll to top"
  >
    <ArrowUp class="w-5 h-5" />
  </button>
{/if}
