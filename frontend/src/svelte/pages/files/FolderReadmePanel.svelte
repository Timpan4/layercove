<script lang="ts">
  import { ChevronDown, ChevronUp, FileText } from '@lucide/svelte';
  import MarkdownIt from 'markdown-it';
  import DOMPurify from 'dompurify';
  import { api } from '../../../api/client';
  import { t } from '../../i18n';
  import { resource } from './resource.svelte';
  let { folderId }: { folderId: number } = $props();
  let collapsed = $state(false);
  const readme = resource(() => api.getLibraryFolderReadme(folderId));
  const markdown = new MarkdownIt({ html: false, linkify: true });
  markdown.renderer.rules.link_open = (tokens, index, options, _env, renderer) => {
    tokens[index].attrSet('target', '_blank');
    tokens[index].attrSet('rel', 'noopener noreferrer');
    return renderer.renderToken(tokens, index, options);
  };
  const data = $derived(readme.data);
  const content = $derived(
    data?.content ? DOMPurify.sanitize(markdown.render(data.content), { ADD_ATTR: ['target'] }) : '',
  );
</script>

{#if data?.filename && !readme.loading}
  <div class="mb-4 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg overflow-hidden">
    <button
      type="button"
      aria-expanded={!collapsed}
      onclick={() => (collapsed = !collapsed)}
      class="flex w-full items-center justify-between gap-2 px-3 py-2 text-left hover:bg-bambu-dark/40 transition-colors"
    >
      <div class="flex items-center gap-2 min-w-0">
        <FileText class="w-4 h-4 text-bambu-green flex-shrink-0" />
        <span class="text-sm font-medium text-white truncate" title={data.filename}>{data.filename}</span>
        {#if data.truncated}<span
            class="text-xs px-1.5 py-0.5 rounded bg-amber-100 dark:bg-amber-500/20 text-amber-700 dark:text-amber-400"
          >
            {$t('fileManager.readme.truncated')}
          </span>{/if}
      </div>
      {#if collapsed}<ChevronDown class="w-4 h-4 text-bambu-gray" />{:else}<ChevronUp
          class="w-4 h-4 text-bambu-gray"
        />{/if}
    </button>
    {#if !collapsed}
      <div
        class="px-4 py-3 border-t border-bambu-dark-tertiary max-h-96 overflow-auto text-sm text-bambu-gray-light leading-relaxed space-y-2 [&_h1]:text-lg [&_h2]:text-base [&_:is(h1,h2,h3,th)]:font-semibold [&_:is(h1,h2,h3,th)]:text-white [&_ul]:list-disc [&_ol]:list-decimal [&_li]:ml-5 [&_code]:text-xs [&_code]:bg-bambu-dark [&_pre]:p-2 [&_pre]:overflow-auto [&_a]:text-bambu-green [&_a:hover]:underline [&_blockquote]:italic [&_blockquote]:border-l-2 [&_blockquote]:pl-3 [&_:is(th,td)]:border [&_:is(th,td)]:p-1"
      >
        {@html content}
      </div>
    {/if}
  </div>
{/if}
