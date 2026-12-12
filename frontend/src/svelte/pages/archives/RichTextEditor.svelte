<script lang="ts">
  import {
    List,
    Bold,
    Italic,
    Underline as UnderlineIcon,
    ListOrdered,
    AlignLeft,
    AlignCenter,
    AlignRight,
    Link as LinkIcon,
    Unlink,
  } from '@lucide/svelte';
  import { t } from '../../i18n';
  import { Editor } from '@tiptap/core';
  import DOMPurify from 'dompurify';
  import StarterKit from '@tiptap/starter-kit';
  import Link from '@tiptap/extension-link';
  import Underline from '@tiptap/extension-underline';
  import TextAlign from '@tiptap/extension-text-align';
  import { TextStyle } from '@tiptap/extension-text-style';
  import Color from '@tiptap/extension-color';
  import Image from '@tiptap/extension-image';

  let {
    content,
    onChange,
    placeholder,
  }: {
    content: string;
    onChange: (html: string) => void;
    placeholder?: string;
  } = $props();

  let editor = $state.raw<Editor>();
  let empty = $state(false);
  let active = $state<string[]>([]);

  function edit(element: HTMLDivElement) {
    const instance = new Editor({
      element,
      onTransaction: ({ editor }) => {
        active = ['bold', 'italic', 'underline', 'bulletList', 'orderedList', 'link'].filter((mark) =>
          editor.isActive(mark),
        );
        for (const textAlign of ['left', 'center', 'right']) {
          if (editor.isActive({ textAlign })) active.push(textAlign);
        }
      },
      extensions: [
        StarterKit.configure({
          heading: false,
          underline: false,
          link: false,
          codeBlock: false,
          code: false,
        }),
        Underline,
        Link.configure({
          openOnClick: false,
          HTMLAttributes: {
            target: '_blank',
            rel: 'noopener noreferrer',
          },
        }),
        TextAlign.configure({
          types: ['paragraph'],
        }),
        TextStyle,
        Color,
        Image.configure({
          HTMLAttributes: {
            style: 'max-width: 100%; height: auto;',
          },
        }),
      ],
      content: DOMPurify.sanitize(content),
      onUpdate: ({ editor }) => {
        empty = editor.isEmpty;
        onChange(editor.getHTML());
      },
      editorProps: {
        attributes: {
          class: 'prose prose-invert prose-sm max-w-none focus:outline-none min-h-[120px] px-3 py-2',
          'aria-label': placeholder || '',
        },
      },
    });
    editor = instance;
    empty = instance.isEmpty;
    return { destroy: () => instance.destroy() };
  }

  function setLink() {
    const target = window.prompt($t('richTextEditor.addLink'));
    if (target) editor?.chain().focus().setLink({ href: target }).run();
  }
</script>

<div class="border border-bambu-dark-tertiary rounded-lg overflow-hidden bg-bambu-dark">
  {#if editor}
    {@const current = editor}
    <div
      class="flex flex-wrap items-center gap-0.5 p-1.5 border-b border-bambu-dark-tertiary bg-bambu-dark-secondary"
    >
      <button
        type="button"
        class="p-1.5 rounded hover:bg-bambu-dark-tertiary aria-pressed:bg-bambu-dark-tertiary aria-pressed:text-bambu-green text-bambu-gray"
        title={$t('richTextEditor.bold')}
        aria-pressed={active.includes('bold')}
        onclick={() => current.chain().focus().toggleBold().run()}
      >
        <Bold class="w-4 h-4" />
      </button>
      <button
        type="button"
        class="p-1.5 rounded hover:bg-bambu-dark-tertiary aria-pressed:bg-bambu-dark-tertiary aria-pressed:text-bambu-green text-bambu-gray"
        title={$t('richTextEditor.italic')}
        aria-pressed={active.includes('italic')}
        onclick={() => current.chain().focus().toggleItalic().run()}
      >
        <Italic class="w-4 h-4" />
      </button>
      <button
        type="button"
        class="p-1.5 rounded hover:bg-bambu-dark-tertiary aria-pressed:bg-bambu-dark-tertiary aria-pressed:text-bambu-green text-bambu-gray"
        title={$t('richTextEditor.underline')}
        aria-pressed={active.includes('underline')}
        onclick={() => current.chain().focus().toggleUnderline().run()}
      >
        <UnderlineIcon class="w-4 h-4" />
      </button>
      <div class="w-px h-5 bg-bambu-dark-tertiary mx-1"></div>
      <button
        type="button"
        class="p-1.5 rounded hover:bg-bambu-dark-tertiary aria-pressed:bg-bambu-dark-tertiary aria-pressed:text-bambu-green text-bambu-gray"
        title={$t('richTextEditor.bulletList')}
        aria-pressed={active.includes('bulletList')}
        onclick={() => current.chain().focus().toggleBulletList().run()}
      >
        <List class="w-4 h-4" />
      </button>
      <button
        type="button"
        class="p-1.5 rounded hover:bg-bambu-dark-tertiary aria-pressed:bg-bambu-dark-tertiary aria-pressed:text-bambu-green text-bambu-gray"
        title={$t('richTextEditor.numberedList')}
        aria-pressed={active.includes('orderedList')}
        onclick={() => current.chain().focus().toggleOrderedList().run()}
      >
        <ListOrdered class="w-4 h-4" />
      </button>
      <div class="w-px h-5 bg-bambu-dark-tertiary mx-1"></div>
      <button
        type="button"
        class="p-1.5 rounded hover:bg-bambu-dark-tertiary aria-pressed:bg-bambu-dark-tertiary aria-pressed:text-bambu-green text-bambu-gray"
        title={$t('richTextEditor.alignLeft')}
        aria-pressed={active.includes('left')}
        onclick={() => current.chain().focus().setTextAlign('left').run()}
      >
        <AlignLeft class="w-4 h-4" />
      </button>
      <button
        type="button"
        class="p-1.5 rounded hover:bg-bambu-dark-tertiary aria-pressed:bg-bambu-dark-tertiary aria-pressed:text-bambu-green text-bambu-gray"
        title={$t('richTextEditor.alignCenter')}
        aria-pressed={active.includes('center')}
        onclick={() => current.chain().focus().setTextAlign('center').run()}
      >
        <AlignCenter class="w-4 h-4" />
      </button>
      <button
        type="button"
        class="p-1.5 rounded hover:bg-bambu-dark-tertiary aria-pressed:bg-bambu-dark-tertiary aria-pressed:text-bambu-green text-bambu-gray"
        title={$t('richTextEditor.alignRight')}
        aria-pressed={active.includes('right')}
        onclick={() => current.chain().focus().setTextAlign('right').run()}
      >
        <AlignRight class="w-4 h-4" />
      </button>
      <div class="w-px h-5 bg-bambu-dark-tertiary mx-1"></div>
      <button
        type="button"
        class="p-1.5 rounded hover:bg-bambu-dark-tertiary aria-pressed:bg-bambu-dark-tertiary aria-pressed:text-bambu-green text-bambu-gray"
        title={$t('richTextEditor.addLink')}
        aria-pressed={active.includes('link')}
        onclick={setLink}
      >
        <LinkIcon class="w-4 h-4" />
      </button>
      {#if active.includes('link')}
        <button
          type="button"
          class="p-1.5 rounded hover:bg-bambu-dark-tertiary aria-pressed:bg-bambu-dark-tertiary aria-pressed:text-bambu-green text-bambu-gray"
          title={$t('richTextEditor.removeLink')}
          aria-pressed={false}
          onclick={() => current.chain().focus().unsetLink().run()}
        >
          <Unlink class="w-4 h-4" />
        </button>
      {/if}
    </div>
  {/if}
  <div class="relative">
    <div use:edit></div>
    {#if empty && placeholder}
      <span class="absolute top-2 left-3 text-sm text-bambu-gray pointer-events-none" aria-hidden="true">{placeholder}</span>
    {/if}
  </div>
</div>
