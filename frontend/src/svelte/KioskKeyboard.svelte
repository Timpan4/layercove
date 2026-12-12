<script lang="ts">
  import { onDestroy, tick } from 'svelte';
  import SimpleKeyboard from 'simple-keyboard/build/index.modern.esm.js';
  import 'simple-keyboard/build/css/index.css';
  import './keyboard.css';

  let { visible = $bindable(false) } = $props();
  const allowed = new Set(['text', 'password', 'email', 'search', 'url', 'number']);
  let active: HTMLInputElement | HTMLTextAreaElement | undefined;
  let closing = $state(false);
  let closingTimer: number | undefined;
  let keyboard: SimpleKeyboard | undefined;

  async function focus(event: FocusEvent) {
    const field = event.target;
    if (closing || !(field instanceof HTMLInputElement || field instanceof HTMLTextAreaElement)) return;
    if (
      field.readOnly ||
      field.closest('[data-vkb="false"]') ||
      (field instanceof HTMLInputElement && !allowed.has(field.type))
    )
      return;
    active = field;
    visible = true;
    await tick();
    keyboard?.setInput(field.value);
    keyboard?.setOptions({ layoutName: 'default' });
    (field.closest('.bg-zinc-800, .rounded-lg, [data-vkb-group]') ?? field).scrollIntoView({
      block: 'nearest',
      behavior: 'smooth',
    });
  }

  function dismiss() {
    closing = true;
    active?.blur();
    active = undefined;
    // Keep the backdrop over the page until the synthesized touch click ends.
    closingTimer = window.setTimeout(() => {
      closing = visible = false;
    }, 400);
  }

  function blur() {
    queueMicrotask(() => {
      if (!closing && active !== document.activeElement) {
        visible = false;
        active = undefined;
      }
    });
  }

  function mountKeyboard(node: HTMLDivElement) {
    keyboard = new SimpleKeyboard(node, {
      theme: 'simple-keyboard vkb-theme',
      preventMouseDownDefault: true,
      layout: {
        default: [
          '1 2 3 4 5 6 7 8 9 0 {bksp}',
          'q w e r t y u i o p',
          '{lock} a s d f g h j k l',
          '{shift} z x c v b n m . @',
          '{space} {close}',
        ],
        shift: [
          '! @ # $ % ^ & * ( ) {bksp}',
          'Q W E R T Y U I O P',
          '{lock} A S D F G H J K L',
          '{shift} Z X C V B N M , _',
          '{space} {close}',
        ],
      },
      display: { '{bksp}': '⌫', '{close}': '✕ Close', '{shift}': '⇧', '{lock}': '⇪', '{space}': ' ' },
      onKeyPress(key: string) {
        if (!keyboard || !active) return;
        if (key === '{shift}' || key === '{lock}') {
          keyboard.setOptions({ layoutName: keyboard.options.layoutName === 'shift' ? 'default' : 'shift' });
        } else if (key === '{close}') dismiss();
        else if (keyboard.options.layoutName === 'shift' && !key.startsWith('{'))
          keyboard.setOptions({ layoutName: 'default' });
      },
      onChange(value: string) {
        if (!active) return;
        active.value = value;
        active.dispatchEvent(new Event('input', { bubbles: true }));
      },
    });
    return {
      destroy: () => {
        keyboard?.destroy();
        keyboard = undefined;
      },
    };
  }
  onDestroy(() => clearTimeout(closingTimer));
</script>

<svelte:document onfocusin={focus} onfocusout={blur} />
{#if visible}
  <button
    tabindex="-1"
    aria-label="Close keyboard"
    class="fixed inset-0 z-[9998] bg-transparent"
    onpointerdown={(event) => {
      event.preventDefault();
      if (!closing) dismiss();
    }}
  ></button>
  {#if !closing}
    <div class="relative z-[9999] shrink-0"><div class="simple-keyboard" use:mountKeyboard></div></div>
  {/if}
{/if}
