<script lang="ts">
  import { type PrototypeVariant, type PrintersPagePrototypeProps } from './PrintersPagePrototypeData';
  import CommandDrawerVariant from './CommandDrawerVariant.svelte';
  import InlineDeckVariant from './InlineDeckVariant.svelte';
  import CommandDeckVariant from './CommandDeckVariant.svelte';
  import FocusBannerVariant from './FocusBannerVariant.svelte';
  import PrototypeSwitcher from './PrototypeSwitcher.svelte';
  import { url } from '../../router';
  import '../../../pages/printers-prototype.css';

  let props: PrintersPagePrototypeProps = $props();
  const searchParams = $derived($url.searchParams);
  function setSearchParams(params: URLSearchParams, options: { replace: boolean }) {
    history[options.replace ? 'replaceState' : 'pushState'](null, '', '?' + params.toString());
  }
  const requested = $derived(searchParams.get('variant'));
  const variant: PrototypeVariant = $derived(
    props.production ? 'd' : requested === 'b' || requested === 'c' || requested === 'd' ? requested : 'a',
  );
  let notice = $state.raw<string | null>(null);
  const changeVariant = (next: PrototypeVariant) => {
    const params = new URLSearchParams(searchParams);
    params.set('variant', next);
    setSearchParams(params, {
      replace: true,
    });
  };
  const showReadOnlyNotice = () => {
    notice = 'Prototype is read-only. Pick a direction before wiring printer actions.';
    window.setTimeout(() => (notice = null), 2600);
  };
  const variantProps = $derived({
    ...props,
    onAction: props.production ? () => undefined : showReadOnlyNotice,
  });
</script>

<div class="lc-prototype min-h-full bg-bambu-dark text-white">
  {#key variant}<div class="lc-variant-enter">
      {#if variant === 'a'}<CommandDrawerVariant {...variantProps} />{/if}
      {#if variant === 'b'}<InlineDeckVariant {...variantProps} />{/if}
      {#if variant === 'c'}<FocusBannerVariant {...variantProps} />{/if}
      {#if variant === 'd'}<CommandDeckVariant {...variantProps} />{/if}
    </div>{/key}
  {#if !props.production && notice}<div
      role="status"
      class="fixed bottom-24 left-1/2 z-[110] -translate-x-1/2 rounded-xl border border-white/10 bg-[#211e29]/95 px-4 py-2.5 text-sm text-white shadow-2xl backdrop-blur-xl"
    >
      {notice}
    </div>{/if}
  {#if !props.production}<PrototypeSwitcher
      current={variant}
      onChange={changeVariant}
      stateLabel={`${props.printers.length}/${props.totalPrinters} shown · read-only demo`}
    />{/if}
</div>
