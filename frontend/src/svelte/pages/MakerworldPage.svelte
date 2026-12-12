<script lang="ts">
  import {
    AlertCircle,
    ArrowRight,
    Check,
    ChevronLeft,
    ChevronRight,
    Download,
    ExternalLink,
    FolderOpen,
    Globe,
    Images,
    Loader2,
    Trash2,
    X,
    Cog,
  } from '@lucide/svelte';
  import { t } from '../i18n';
  import Button from '../Button.svelte';
  import { dialog } from './files/dialog';
  import { onDestroy } from 'svelte';
  import DOMPurify from 'dompurify';
  import { api, type MakerworldImportResponse, type MakerworldResolvedModel } from '../../api/client';
  import { openInSlicer } from '../../utils/slicer';
  import { showToast } from '../toast.svelte';
  import { hasPermission } from '../auth.svelte';
  import ConfirmModal from './files/ConfirmModal.svelte';
  import SliceModal from './files/SliceModal.svelte';
  import { folderOptions } from './files/folders';
  import { resource } from './files/resource.svelte';
  const fieldId = $props.id();
  const canImport = $derived(hasPermission('makerworld:import'));
  function pickString(obj: Record<string, unknown> | undefined, key: string): string {
    const value = obj?.[key];
    return typeof value === 'string' ? value : '';
  }

  // Rewrite MakerWorld CDN URLs inside HTML content (design summary, etc.) to
  // use Bambuddy's thumbnail proxy. MakerWorld summaries are authored HTML and
  // commonly contain ``<img src="https://makerworld.bblmw.com/...">`` tags;
  // Bambuddy's img-src CSP only allows ``'self' data: blob:``, so these would
  // otherwise be blocked. Pairs with ``proxyCdn`` below for explicit <img>
  // renders.
  function proxyCdnUrlsInHtml(html: string): string {
    return html.replace(
      /(https?:\/\/(?:makerworld|public-cdn)\.bblmw\.com\/[^\s"']+)/gi,
      (match) => `/api/v1/makerworld/thumbnail?url=${encodeURIComponent(match)}`,
    );
  }

  // MakerWorld CDN images can't be hotlinked — Bambuddy's img-src CSP blocks
  // external hosts. Route them through the /makerworld/thumbnail proxy.
  // Empty string in → empty string out so the ``{coverUrl && ...}`` checks
  // in the render keep short-circuiting.
  function proxyCdn(url: string): string {
    if (!url) return '';
    if (!/^https?:\/\/(makerworld|public-cdn)\.bblmw\.com\//i.test(url)) return url;
    return `/api/v1/makerworld/thumbnail?url=${encodeURIComponent(url)}`;
  }
  function pickNumber(obj: Record<string, unknown> | undefined, key: string): number | null {
    const value = obj?.[key];
    return typeof value === 'number' ? value : null;
  }
  function isRecord(value: unknown): value is Record<string, unknown> {
    return value !== null && typeof value === 'object' && !Array.isArray(value);
  }
  function pickObject(
    obj: Record<string, unknown> | undefined,
    key: string,
  ): Record<string, unknown> | undefined {
    const value = obj?.[key];
    return isRecord(value) ? value : undefined;
  }

  let urlInput = $state('');
  let resolved = $state<MakerworldResolvedModel | null>(null);
  // Selected target folder. ``null`` means "let the backend use the default
  // MakerWorld folder" (auto-created if missing). Any other value is the id
  // of a user-selected folder; external read-only folders are filtered out
  // of the picker because the backend rejects those with 403.
  let selectedFolderId = $state<number | null>(null);
  // Bulk-import progress. ``null`` when idle; ``{current, total}`` while
  // the "Import all" button is walking through ``instances[]``.
  let bulkProgress = $state<{ current: number; total: number } | null>(null);
  // Pending delete confirmation. ``null`` when no modal is open; otherwise
  // carries the ids/filename needed to run the delete when the user confirms.
  // Kept separate from the mutation state so the modal renders as soon as the
  // user clicks the trash icon, not only while the request is in flight.
  let pendingDelete = $state<{ libraryFileId: number; profileId: number; filename: string } | null>(null);
  // Lightbox state for the image gallery. When ``null`` the lightbox is closed.
  // ``images`` is the set of {name, url} captured at click-time (we don't mutate
  // it while the lightbox is open, so navigation is stable even if the underlying
  // instance array changes underneath).
  let lightbox = $state<{ images: Array<{ name: string; url: string }>; index: number } | null>(null);
  let importsByProfile = $state<Record<number, MakerworldImportResponse>>({});
  let sliceModalSource = $state<{ kind: 'libraryFile'; id: number; filename: string } | null>(null);
  let resolving = $state(false);
  let deleting = $state(false);
  let active = $state<{ instanceId: number; slice: boolean } | null>(null);
  let importElapsed = $state(0);
  let generation = 0;
  onDestroy(() => {
    generation++;
  });
  const statusQuery = resource(api.getMakerworldStatus);
  const foldersQuery = resource(() => api.getLibraryFolders());
  const recentQuery = resource(() => api.getMakerworldRecentImports(10));
  const settingsQuery = resource(api.getSettings);
  const useSlicerApi = $derived(settingsQuery.data?.use_slicer_api ?? false);
  const apiSlicer = $derived(settingsQuery.data?.preferred_slicer || 'bambu_studio');
  const preferredSlicer = $derived(
    useSlicerApi ? apiSlicer : settingsQuery.data?.open_in_slicer || apiSlicer,
  );
  const preferredSlicerName = $derived(preferredSlicer === 'orcaslicer' ? 'OrcaSlicer' : 'Bambu Studio');
  const importPhaseLabel = $derived(
    importElapsed < 1 ? $t('makerworld.phaseResolving') : $t('makerworld.phaseDownloading'),
  );
  $effect(() => {
    if (!active) return;
    const start = Date.now();
    const timer = setInterval(() => {
      importElapsed = Math.floor((Date.now() - start) / 1000);
    }, 1000);
    return () => clearInterval(timer);
  });
  function openSliceForLibraryFile(id: number, filename: string) {
    sliceModalSource = { kind: 'libraryFile', id, filename };
  }
  function editUrl(next: string) {
    if (next.trim() !== urlInput.trim()) {
      generation++;
      resolved = null;
      resolving = false;
      importsByProfile = {};
    }
    urlInput = next;
  }
  async function handleResolve(e: SubmitEvent) {
    e.preventDefault();
    const value = urlInput.trim();
    if (!value || resolving || active || bulkProgress) return;
    const request = ++generation;
    resolving = true;
    try {
      const result = await api.resolveMakerworldUrl(value);
      if (request !== generation) return;
      resolved = result;
      importsByProfile = {};
    } catch (err) {
      if (request === generation)
        showToast(err instanceof Error ? err.message : $t('makerworld.errors.resolveFailed'), 'error');
    } finally {
      if (request === generation) resolving = false;
    }
  }
  function refreshLibrary() {
    foldersQuery.refresh();
    recentQuery.refresh();
  }
  async function importPlate(instanceId: number, profileId: number | null, slice: boolean) {
    if (!resolved || !canImport || !canDownload || active) return;
    const request = generation;
    active = { instanceId, slice };
    importElapsed = 0;
    try {
      const data = await api.importMakerworldInstance(
        resolved.model_id,
        instanceId,
        profileId,
        selectedFolderId,
      );
      if (request !== generation) return;
      if (data.profile_id != null) importsByProfile[data.profile_id] = data;
      if (!bulkProgress) refreshLibrary();
      if (slice) {
        if (useSlicerApi) openSliceForLibraryFile(data.library_file_id, data.filename);
        else await handleOpenInSlicer(data.library_file_id, data.filename, preferredSlicer);
      } else
        showToast(
          data.was_existing
            ? $t('makerworld.alreadyInLibrary')
            : $t('makerworld.importSuccess', { filename: data.filename }),
          'success',
        );
    } catch (err) {
      if (request === generation)
        showToast(err instanceof Error ? err.message : $t('makerworld.errors.downloadFailed'), 'error');
    } finally {
      active = null;
    }
  }
  async function handleImportAll() {
    if (!resolved || !canImport || !canDownload || active || bulkProgress) return;
    const request = generation;
    const remaining = resolved.instances.filter((inst) => {
      const id = pickNumber(inst, 'profileId');
      return id !== null && !importsByProfile[id] && pickNumber(inst, 'id') !== null;
    });
    try {
      for (const [idx, inst] of remaining.entries()) {
        if (request !== generation) break;
        const instanceId = pickNumber(inst, 'id');
        const profileId = pickNumber(inst, 'profileId');
        if (instanceId === null || profileId === null) continue;
        bulkProgress = { current: idx + 1, total: remaining.length };
        await importPlate(instanceId, profileId, false);
      }
    } finally {
      bulkProgress = null;
      if (request === generation) refreshLibrary();
    }
  }
  async function deleteImport() {
    if (!pendingDelete || deleting) return;
    deleting = true;
    const { libraryFileId, profileId } = pendingDelete;
    try {
      await api.deleteLibraryFile(libraryFileId);
      delete importsByProfile[profileId];
      refreshLibrary();
      showToast($t('makerworld.importDeleted'), 'success');
    } catch (err) {
      showToast(err instanceof Error ? err.message : $t('makerworld.errors.deleteFailed'), 'error');
    } finally {
      pendingDelete = null;
      deleting = false;
    }
  }
  function step(amount: number) {
    if (lightbox) lightbox.index = Math.max(0, Math.min(lightbox.images.length - 1, lightbox.index + amount));
  }
  // Extract the gallery images for a plate. MakerWorld returns an ``instance.pictures``
  // array of {name, url, isRealLifePhoto}; falls back to the single ``cover`` URL
  // when pictures is empty so the lightbox still shows something.
  const getInstanceImages = (inst: Record<string, unknown>): Array<{ name: string; url: string }> => {
    const pictures = Array.isArray(inst['pictures']) ? (inst['pictures'] as unknown[]) : [];
    const fromPictures = pictures
      .filter(isRecord)
      .map((p) => ({ name: pickString(p, 'name') || 'image', url: pickString(p, 'url') }))
      .filter((p) => p.url);
    if (fromPictures.length > 0) return fromPictures;
    const cover = pickString(inst, 'cover');
    return cover ? [{ name: 'cover', url: cover }] : [];
  };
  const handleOpenInSlicer = async (
    fileId: number,
    filename: string,
    slicer: 'bambu_studio' | 'orcaslicer',
  ) => {
    // Slicer protocol handlers can't send Authorization headers, so we mint a
    // short-lived single-use path-embedded token and hand the slicer that URL
    // instead of the auth-gated /download endpoint. Mirrors ArchivesPage's
    // ``openInSlicerWithToken`` pattern.
    try {
      const { token } = await api.createLibrarySlicerToken(fileId);
      const path = api.getLibrarySlicerDownloadUrl(fileId, token, filename);
      openInSlicer(`${window.location.origin}${path}`, slicer);
    } catch {
      // Auth-disabled fallback — the plain download URL is already public
      // in that case.
      const path = api.getLibraryFileDownloadUrl(fileId);
      openInSlicer(`${window.location.origin}${path}`, slicer);
    }
  };

  const design = $derived(resolved?.design);
  const creator = $derived(pickObject(design, 'designCreator'));
  const instances = $derived(resolved?.instances ?? []);
  const alreadyImported = $derived((resolved?.already_imported_library_ids.length ?? 0) > 0);

  const hasToken = $derived(statusQuery.data?.has_cloud_token ?? false);
  // Only block Print Now / Import actions on an import-capable login.
  // Browse/resolve works anonymously.
  const canDownload = $derived(statusQuery.data?.can_download ?? false);

  const coverUrl = $derived(pickString(design, 'coverUrl'));
  const title = $derived(pickString(design, 'title'));
  const summaryHtml = $derived(pickString(design, 'summary'));
  const license = $derived(pickString(design, 'license'));
  const downloadCount = $derived(pickNumber(design, 'downloadCount'));
</script>

<div class="p-4 md:p-8 max-w-screen-2xl space-y-6">
  <div>
    <h1 class="text-2xl font-bold text-white flex items-center gap-3">
      <Globe class="w-7 h-7 text-bambu-green" />
      {$t('makerworld.title')}
    </h1>
    <p class="text-bambu-gray mt-1">
      {$t('makerworld.description')}
    </p>
  </div>

  <div class="grid gap-6 lg:grid-cols-[1fr_20rem]">
    <div class="space-y-6 min-w-0">
      {#if !hasToken}<div
          class="bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary card-shadow border-amber-300 dark:border-amber-700 bg-amber-50 dark:bg-amber-900/20"
        >
          <div class="p-6">
            <div class="flex items-start gap-3 py-2">
              <AlertCircle class="w-5 h-5 text-amber-600 dark:text-amber-400 mt-0.5 shrink-0" />
              <div class="text-sm">
                <p class="font-medium text-amber-900 dark:text-amber-100">
                  {$t('makerworld.signInRequiredTitle')}
                </p>
                <p class="text-amber-800 dark:text-amber-200 mt-1">
                  {$t('makerworld.signInRequiredBody')}{' '}
                  <a href={'/profiles'} class="underline">
                    {$t('makerworld.openCloudSettings')}
                  </a>
                </p>
              </div>
            </div>
          </div>
        </div>{/if}

      <div class="bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary card-shadow">
        <div class="px-6 py-4 border-b border-bambu-dark-tertiary">
          <h2 class="text-lg font-semibold">{$t('makerworld.pasteUrlHeader')}</h2>
        </div>
        <div class="p-6">
          <label for={`${fieldId}-url`} class="block text-sm text-gray-600 dark:text-gray-400 mb-2">
            {$t('makerworld.urlLabel')}
          </label>
          <form onsubmit={handleResolve} class="flex gap-2">
            <input
              id={`${fieldId}-url`}
              type="text"
              value={urlInput}
              oninput={(e) => editUrl(e.currentTarget.value)}
              placeholder={$t('makerworld.pasteUrlPlaceholder')}
              class="flex-1 min-w-0 px-3 py-2 border rounded bg-white dark:bg-gray-800 border-gray-300 dark:border-gray-700"
              autocomplete="off"
            />
            <Button
              type="submit"
              variant="primary"
              disabled={!urlInput.trim() || resolving || !!active || !!bulkProgress}
            >
              {#if resolving}<Loader2 class="w-4 h-4 animate-spin" />{:else}<ArrowRight
                  class="w-4 h-4"
                />{/if}
              <span class="ml-2">{$t('makerworld.resolveButton')}</span>
            </Button>
          </form>
        </div>
      </div>

      {#if resolved}<div
          class="bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary card-shadow"
        >
          <div class="p-6">
            <div class="flex gap-4 py-2">
              {#if coverUrl}<img
                  src={proxyCdn(coverUrl)}
                  alt={title}
                  class="w-32 h-32 object-cover rounded"
                  loading="lazy"
                />{/if}
              <div class="flex-1 min-w-0">
                <h3 class="text-xl font-semibold truncate">{title || $t('makerworld.untitledModel')}</h3>
                {#if creator}<p class="text-sm text-gray-600 dark:text-gray-400 mt-1">
                    {$t('makerworld.byCreator', { name: pickString(creator, 'name') })}
                  </p>{/if}
                <div class="flex flex-wrap gap-3 mt-2 text-xs text-gray-500 dark:text-gray-400">
                  {#if downloadCount !== null}<span>
                      {$t('makerworld.downloadsCount', { count: downloadCount })}
                    </span>{/if}
                  {#if license}<span>{$t('makerworld.licensePrefix')}: {license}</span>{/if}
                  {#if alreadyImported}<span
                      class="inline-flex items-center gap-1 text-emerald-600 dark:text-emerald-400"
                    >
                      <Check class="w-3 h-3" />
                      {$t('makerworld.alreadyImported')}
                    </span>{/if}
                </div>
                {#if summaryHtml}<div
                    class="mt-3 text-sm prose prose-sm max-w-none dark:prose-invert line-clamp-3"
                  >
                    {@html DOMPurify.sanitize(proxyCdnUrlsInHtml(summaryHtml))}
                  </div>{/if}
                {#if resolved}<a
                    href={`https://makerworld.com/models/${resolved.model_id}${resolved.profile_id ? `#profileId-${resolved.profile_id}` : ''}`}
                    target="_blank"
                    rel="noopener noreferrer"
                    class="mt-3 inline-flex items-center gap-1 text-xs text-brand-500 hover:underline"
                  >
                    <ExternalLink class="w-3 h-3" />
                    {$t('makerworld.openOnMakerworld')}
                  </a>{/if}
              </div>
            </div>
          </div>
        </div>{/if}

      {#if resolved && instances.length > 0}<div
          class="bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary card-shadow"
        >
          <div class="px-6 py-4 border-b border-bambu-dark-tertiary">
            <div class="flex flex-wrap items-center justify-between gap-3">
              <h2 class="text-lg font-semibold">
                {$t('makerworld.platesHeader', { count: instances.length })}
              </h2>
              <div class="flex flex-wrap items-center gap-2 min-w-0 max-w-full">
                <label for={`${fieldId}-folder`} class="text-xs text-gray-600 dark:text-gray-400">
                  {$t('makerworld.importTo')}
                </label>
                <select
                  id={`${fieldId}-folder`}
                  value={selectedFolderId ?? ''}
                  onchange={(e) =>
                    (selectedFolderId = e.currentTarget.value ? Number(e.currentTarget.value) : null)}
                  class="min-w-0 max-w-full text-sm px-2 py-1 border rounded bg-white dark:bg-gray-800 border-gray-300 dark:border-gray-700"
                  disabled={bulkProgress !== null}
                >
                  <option value="">{$t('makerworld.folderAuto')}</option>
                  {#each folderOptions(foldersQuery.data ?? [], true) as { folder, depth } (folder.id)}
                    <option value={folder.id}>
                      {`${'— '.repeat(depth)}${folder.name}`}
                    </option>
                  {/each}
                </select>
                <Button
                  variant="primary"
                  size="sm"
                  disabled={!canImport || !canDownload || bulkProgress !== null || active !== null}
                  onclick={handleImportAll}
                >
                  {#if bulkProgress !== null}
                    <Loader2 class="w-4 h-4 animate-spin" />
                    <span class="ml-2">
                      {$t('makerworld.importAllProgress', {
                        current: bulkProgress.current,
                        total: bulkProgress.total,
                      })}
                      {#if importElapsed > 0}{` · ${importPhaseLabel} · ${importElapsed}s`}{/if}
                    </span>
                  {:else}
                    <Download class="w-4 h-4" />
                    <span class="ml-2">{$t('makerworld.importAll')}</span>
                  {/if}
                </Button>
              </div>
            </div>
          </div>
          <div class="p-6">
            <div class="grid gap-3">
              {#each instances as inst, idx}
                {@const instanceId = pickNumber(inst, 'id')}
                {@const profileId = pickNumber(inst, 'profileId')}
                {@const instanceTitle = pickString(inst, 'title')}
                {@const cover = pickString(inst, 'cover')}
                {@const materialCnt = pickNumber(inst, 'materialCnt')}
                {@const needAms = inst?.['needAms'] === true}
                {@const downloadsOnInstance = pickNumber(inst, 'downloadCount')}
                {@const primaryPrinter = pickString(pickObject(inst, 'compatibility'), 'devProductName')}
                {@const others = inst['otherCompatibility']}
                {@const otherPrinters = Array.isArray(others)
                  ? others
                      .filter(isRecord)
                      .map((item) => pickString(item, 'devProductName'))
                      .filter(Boolean)
                  : []}
                {#if instanceId !== null}{@const isImporting =
                    active?.instanceId === instanceId && !active.slice}
                  {@const isPrinting = active?.instanceId === instanceId && active.slice}
                  {@const gallery = getInstanceImages(inst)}
                  {@const canOpen = gallery.length > 0}
                  {@const imported = profileId !== null ? importsByProfile[profileId] : undefined}
                  <div class="flex flex-col gap-2 p-3 border rounded border-gray-200 dark:border-gray-700">
                    <div class="flex flex-wrap gap-3 items-center">
                      <button
                        type="button"
                        disabled={!canOpen}
                        onclick={() => canOpen && (lightbox = { images: gallery, index: 0 })}
                        class="relative w-16 h-16 shrink-0 rounded overflow-hidden group"
                        aria-label={$t('makerworld.openGallery')}
                      >
                        {#if cover}<img
                            src={proxyCdn(cover)}
                            alt=""
                            class="w-16 h-16 object-cover"
                            loading="lazy"
                          />{:else}<div class="w-16 h-16 bg-gray-100 dark:bg-gray-800"></div>{/if}
                        {#if gallery.length > 1}<span
                            class="absolute bottom-0.5 right-0.5 bg-black/70 text-white text-[10px] px-1.5 py-0.5 rounded flex items-center gap-1"
                          >
                            <Images class="w-2.5 h-2.5" />
                            {gallery.length}
                          </span>{/if}
                      </button>
                      <div class="flex-1 min-w-0">
                        <p class="font-medium truncate">
                          {instanceTitle || $t('makerworld.plateDefaultName', { n: idx + 1 })}
                        </p>
                        <div class="flex flex-wrap gap-3 text-xs text-gray-500 dark:text-gray-400 mt-1">
                          {#if primaryPrinter}<span class="font-medium text-gray-700 dark:text-gray-300">
                              {$t('makerworld.slicedFor', {
                                printer: primaryPrinter,
                                defaultValue: 'Sliced for {{printer}}',
                              })}
                            </span>{/if}
                          {#if materialCnt !== null}<span>
                              {$t('makerworld.materialCount', { count: materialCnt })}
                            </span>{/if}
                          {#if needAms}<span>{$t('makerworld.amsRequired')}</span>{/if}
                          {#if downloadsOnInstance !== null}<span>
                              {$t('makerworld.downloadsCount', { count: downloadsOnInstance })}
                            </span>{/if}
                        </div>
                        {#if otherPrinters.length > 0}<p
                            class="text-xs text-gray-500 dark:text-gray-400 mt-1"
                            title={otherPrinters.join(', ')}
                          >
                            {$t('makerworld.alsoCompatible', {
                              printers:
                                otherPrinters.slice(0, 6).join(', ') + (otherPrinters.length > 6 ? '…' : ''),
                              defaultValue: 'Also marked compatible: {{printers}}',
                            })}
                          </p>{/if}
                      </div>
                      <div class="flex w-full flex-wrap gap-2 sm:w-auto sm:shrink-0">
                        <Button
                          variant="ghost"
                          size="sm"
                          disabled={!canImport || !canDownload || active !== null || bulkProgress !== null}
                          onclick={() => importPlate(instanceId, profileId, false)}
                          title={!canDownload ? $t('makerworld.signInRequiredTitle') : undefined}
                        >
                          {#if isImporting}
                            <Loader2 class="w-4 h-4 animate-spin" />
                            <span class="ml-2">
                              {importPhaseLabel}
                              {#if importElapsed > 0}{` · ${importElapsed}s`}{/if}
                            </span>
                          {:else}
                            <Download class="w-4 h-4" />
                            <span class="ml-2">{$t('makerworld.importToLibrary')}</span>
                          {/if}
                        </Button>
                        <Button
                          variant="primary"
                          size="sm"
                          disabled={!canImport || !canDownload || active !== null || bulkProgress !== null}
                          onclick={() => importPlate(instanceId, profileId, true)}
                          title={!canDownload ? $t('makerworld.signInRequiredTitle') : undefined}
                        >
                          {#if isPrinting}
                            <Loader2 class="w-4 h-4 animate-spin" />
                            <span class="ml-2">
                              {importPhaseLabel}
                              {#if importElapsed > 0}{` · ${importElapsed}s`}{/if}
                            </span>
                          {:else}
                            <ExternalLink class="w-4 h-4" />
                            <span class="ml-2">
                              {$t('makerworld.sliceIn', { slicer: preferredSlicerName })}
                            </span>
                          {/if}
                        </Button>
                      </div>
                    </div>
                    {#if imported}<div class="flex flex-wrap items-center gap-2 sm:pl-20 text-xs">
                        <Check class="w-3.5 h-3.5 text-emerald-600 dark:text-emerald-400 shrink-0" />
                        <span class="text-emerald-700 dark:text-emerald-300">
                          {imported.was_existing
                            ? $t('makerworld.lastImportAlreadyInLibrary')
                            : $t('makerworld.lastImportSuccess')}
                        </span>
                        <Button
                          variant="ghost"
                          size="sm"
                          onclick={() => {
                            const target = imported.folder_id
                              ? `/files?folder=${imported.folder_id}`
                              : '/files';
                            history.pushState(null, '', target);
                          }}
                        >
                          <FolderOpen class="w-3.5 h-3.5" />
                          <span class="ml-1.5">{$t('makerworld.viewInLibrary')}</span>
                        </Button>
                        {#if useSlicerApi}<Button
                            variant="ghost"
                            size="sm"
                            onclick={() =>
                              openSliceForLibraryFile(imported.library_file_id, imported.filename)}
                          >
                            <Cog class="w-3.5 h-3.5" />
                            <span class="ml-1.5">{$t('slice.action', 'Slice')}</span>
                          </Button>{:else}
                          <Button
                            variant="ghost"
                            size="sm"
                            onclick={() =>
                              handleOpenInSlicer(imported.library_file_id, imported.filename, 'bambu_studio')}
                          >
                            <ExternalLink class="w-3.5 h-3.5" />
                            <span class="ml-1.5">{$t('makerworld.openInBambuStudio')}</span>
                          </Button>
                          <Button
                            variant="ghost"
                            size="sm"
                            onclick={() =>
                              handleOpenInSlicer(imported.library_file_id, imported.filename, 'orcaslicer')}
                          >
                            <ExternalLink class="w-3.5 h-3.5" />
                            <span class="ml-1.5">{$t('makerworld.openInOrcaSlicer')}</span>
                          </Button>
                        {/if}
                        <div class="ml-auto">
                          <Button
                            variant="ghost"
                            size="sm"
                            disabled={deleting && pendingDelete?.profileId === profileId}
                            onclick={() => {
                              if (profileId === null) return;
                              pendingDelete = {
                                libraryFileId: imported.library_file_id,
                                profileId,
                                filename: imported.filename,
                              };
                            }}
                            title={$t('makerworld.deleteImport')}
                          >
                            {#if deleting && pendingDelete?.profileId === profileId}<Loader2
                                class="w-3.5 h-3.5 animate-spin"
                              />{:else}<Trash2 class="w-3.5 h-3.5 text-red-500" />{/if}
                          </Button>
                        </div>
                      </div>{/if}
                  </div>{/if}
              {/each}
            </div>
          </div>
        </div>{/if}
    </div>

    <aside class="lg:sticky lg:top-6 lg:self-start min-w-0">
      {#if recentQuery.data && recentQuery.data.length > 0}<div
          class="bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary card-shadow"
        >
          <div class="px-6 py-4 border-b border-bambu-dark-tertiary">
            <h2 class="text-base font-semibold">{$t('makerworld.recentImportsHeader')}</h2>
          </div>
          <div class="p-6">
            <div class="flex flex-col gap-2 max-h-[28rem] overflow-y-auto -mx-2 px-2">
              {#each recentQuery.data as item (item.library_file_id)}
                <div class="flex gap-2 p-2 border rounded border-gray-200 dark:border-gray-700">
                  {#if item.thumbnail_path}<img
                      src={api.getLibraryFileThumbnailUrl(item.library_file_id)}
                      alt=""
                      class="w-12 h-12 shrink-0 object-cover rounded bg-gray-100 dark:bg-gray-800"
                      loading="lazy"
                    />{:else}<div class="w-12 h-12 shrink-0 rounded bg-gray-100 dark:bg-gray-800"></div>{/if}
                  <div class="flex-1 min-w-0 flex flex-col gap-1">
                    <p class="text-xs font-medium truncate" title={item.filename}>
                      {item.filename}
                    </p>
                    <div class="flex gap-0.5">
                      <Button
                        variant="ghost"
                        size="sm"
                        onclick={() => {
                          const target = item.folder_id ? `/files?folder=${item.folder_id}` : '/files';
                          history.pushState(null, '', target);
                        }}
                        title={$t('makerworld.viewInLibrary')}
                      >
                        <FolderOpen class="w-3.5 h-3.5" />
                      </Button>
                      {#if useSlicerApi}<Button
                          variant="ghost"
                          size="sm"
                          onclick={() => openSliceForLibraryFile(item.library_file_id, item.filename)}
                          title={$t('slice.action', 'Slice')}
                        >
                          <Cog class="w-3.5 h-3.5" />
                        </Button>{:else}<Button
                          variant="ghost"
                          size="sm"
                          onclick={() =>
                            handleOpenInSlicer(item.library_file_id, item.filename, 'bambu_studio')}
                          title={$t('makerworld.openInBambuStudio')}
                        >
                          <ExternalLink class="w-3.5 h-3.5" />
                        </Button>{/if}
                      {#if item.source_url}<a
                          href={item.source_url}
                          target="_blank"
                          rel="noopener noreferrer"
                          class="inline-flex items-center justify-center h-7 w-7 rounded text-gray-500 hover:text-gray-700 dark:hover:text-gray-300"
                          title={$t('makerworld.openOnMakerworld')}
                        >
                          <Globe class="w-3.5 h-3.5" />
                        </a>{/if}
                    </div>
                  </div>
                </div>
              {/each}
            </div>
          </div>
        </div>{/if}
    </aside>
  </div>

  <p class="text-xs text-gray-500 dark:text-gray-400 pt-4 border-t border-gray-200 dark:border-gray-700">
    {$t('makerworld.disclaimer')}
  </p>

  {#if pendingDelete}<ConfirmModal
      title={$t('makerworld.deleteImport')}
      message={$t('makerworld.confirmDelete', { filename: pendingDelete.filename })}
      confirmText={$t('makerworld.deleteImport')}
      variant="danger"
      isLoading={deleting}
      loadingText={$t('makerworld.importDeleting')}
      onCancel={() => (pendingDelete = null)}
      onConfirm={deleteImport}
    />{/if}

  {#if sliceModalSource}<SliceModal
      source={sliceModalSource}
      onClose={() => (sliceModalSource = null)}
    />{/if}

  {#if lightbox}<div
      class="fixed inset-0 bg-black/90 flex items-center justify-center z-50"
      onpointerup={(e) => {
        if (e.target === e.currentTarget) lightbox = null;
      }}
      use:dialog={{ close: () => (lightbox = null) }}
      tabindex="-1"
      aria-label={$t('makerworld.openGallery')}
      onkeydown={(e) => {
        if (e.key === 'ArrowLeft') step(-1);
        else if (e.key === 'ArrowRight') step(1);
      }}
      role="dialog"
      aria-modal="true"
    >
      <button
        type="button"
        class="absolute top-4 right-4 p-2 bg-white/10 hover:bg-white/20 rounded-full text-white"
        onclick={(e) => {
          e.stopPropagation();
          lightbox = null;
        }}
        aria-label={$t('common.close', 'Close')}
      >
        <X class="w-5 h-5" />
      </button>
      {#if lightbox.images.length > 1}
        <button
          type="button"
          class="absolute left-4 p-2 bg-white/10 hover:bg-white/20 rounded-full text-white disabled:opacity-30"
          disabled={lightbox.index === 0}
          onclick={(e) => {
            e.stopPropagation();
            step(-1);
          }}
          aria-label={$t('makerworld.galleryPrev')}
        >
          <ChevronLeft class="w-6 h-6" />
        </button>
        <button
          type="button"
          class="absolute right-4 p-2 bg-white/10 hover:bg-white/20 rounded-full text-white disabled:opacity-30"
          disabled={lightbox.index >= lightbox.images.length - 1}
          onclick={(e) => {
            e.stopPropagation();
            step(1);
          }}
          aria-label={$t('makerworld.galleryNext')}
        >
          <ChevronRight class="w-6 h-6" />
        </button>
      {/if}
      <img
        src={proxyCdn(lightbox.images[lightbox.index].url)}
        alt={lightbox.images[lightbox.index].name}
        class="max-w-[90vw] max-h-[90vh] object-contain"
      />
      {#if lightbox.images.length > 1}<div
          class="absolute bottom-6 left-1/2 -translate-x-1/2 text-white bg-black/60 px-3 py-1 rounded text-xs"
        >
          {lightbox.index + 1} / {lightbox.images.length}
        </div>{/if}
    </div>{/if}
</div>
