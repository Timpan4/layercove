<script lang="ts">
  import { Download, X, Pencil, Film, Play, Pause, SkipBack, SkipForward } from '@lucide/svelte';
  import { t } from '../../i18n';
  import { showToast } from '../../toast.svelte';
  import Button from '../../Button.svelte';
  import Dialog from './Dialog.svelte';
  import { untrack } from 'svelte';
  import TimelapseEditorModal from './TimelapseEditorModal.svelte';
  import { formatMediaTime } from '../../../utils/date';
  import { subscribeMediaToken, withMediaToken } from '../../../api/client';

  interface TimelapseViewerProps {
    src: string;
    title: string;
    downloadFilename: string;
    archiveId?: number;
    canEdit: boolean;
    onClose: () => void;
    onEdit?: () => void;
  }

  const SPEED_OPTIONS = [0.25, 0.5, 0.75, 1, 1.5, 2, 3, 4];
  let { src, title, downloadFilename, archiveId, onClose, onEdit, canEdit }: TimelapseViewerProps = $props();

  let videoRef = $state<HTMLVideoElement>();
  const initialSource = untrack(() => withMediaToken(src));
  let failedPlayback: { position: number; playing: boolean } | null;
  let isPlaying = $state(true);
  let playbackRate = $state(1);
  let currentTime = $state(0);
  let duration = $state(0);
  let showEditor = $state(false);
  $effect(() => {
    const video = videoRef;
    if (video) {
      video.defaultPlaybackRate = playbackRate;
      video.playbackRate = playbackRate;
    }
  });

  const togglePlay = () => {
    const video = videoRef;
    if (!video) return;
    if (isPlaying) {
      video.pause();
    } else {
      video.play().catch((error) => showToast(error.message, 'error'));
    }
  };

  const handleSeek = (e: Event & { currentTarget: HTMLInputElement }) => {
    const video = videoRef;
    if (!video) return;
    video.currentTime = parseFloat(e.currentTarget.value);
  };

  const skipBackward = () => {
    const video = videoRef;
    if (!video) return;
    video.currentTime = Math.max(0, video.currentTime - 5);
  };

  const skipForward = () => {
    const video = videoRef;
    if (!video) return;
    video.currentTime = Math.min(duration, video.currentTime + 5);
  };

  const handleDownload = () => {
    const link = document.createElement('a');
    link.href = withMediaToken(src);
    link.download = downloadFilename;
    link.click();
  };

  const retryWithCurrentCredential = () => {
    const video = videoRef;
    const playback = failedPlayback;
    const failedUrl = video?.getAttribute('src');
    if (!video || !playback || !failedUrl) return;
    const retryUrl = withMediaToken(failedUrl);
    if (retryUrl !== failedUrl) {
      video.autoplay = playback.playing;
      video.setAttribute('src', retryUrl);
    }
  };
  $effect(() => subscribeMediaToken(retryWithCurrentCredential));

  const handleVideoError = (event: Event) => {
    if (!(event.currentTarget instanceof HTMLVideoElement)) return;
    failedPlayback ??= { position: event.currentTarget.currentTime, playing: isPlaying };
    retryWithCurrentCredential();
  };

  const restorePlayback = (event: Event & { currentTarget: HTMLVideoElement }) => {
    const playback = failedPlayback;
    if (!playback) return;
    failedPlayback = null;
    const video = event.currentTarget;
    video.currentTime = Math.min(playback.position, video.duration);
    video.playbackRate = playbackRate;
  };
</script>

<Dialog label={title} {onClose}>
  <div class="relative bg-bambu-dark-secondary rounded-xl max-w-4xl w-full mx-4 max-h-full overflow-y-auto">
    <!-- Header -->
    <div class="flex items-center justify-between flex-wrap gap-2 p-4 border-b border-bambu-dark-tertiary">
      <h3 class="text-lg font-semibold text-white flex items-center gap-2">
        <Film class="w-5 h-5 text-bambu-green" />
        {title}
      </h3>
      <div class="flex items-center gap-2">
        {#if archiveId && canEdit}
          <Button
            variant="secondary"
            size="sm"
            onclick={() => {
              videoRef?.pause();
              showEditor = true;
            }}
          >
            <Pencil class="w-4 h-4" />
            Edit
          </Button>
        {/if}
        <Button variant="secondary" size="sm" onclick={handleDownload}>
          <Download class="w-4 h-4" />
          Download
        </Button>
        <button
          aria-label={$t('common.close')}
          onclick={onClose}
          class="p-1 hover:bg-bambu-dark-tertiary rounded transition-colors"
        >
          <X class="w-5 h-5 text-bambu-gray" />
        </button>
      </div>
    </div>
    <!-- Video -->
    <div class="p-4">
      <button class="block w-full" aria-label={isPlaying ? 'Pause' : 'Play'} onclick={togglePlay}>
        <!-- svelte-ignore a11y_media_has_caption (silent printer timelapse) -->
        <video
          bind:this={videoRef}
          src={initialSource}
          autoplay
          playsinline
          ontimeupdate={(event) => (currentTime = event.currentTarget.currentTime)}
          ondurationchange={(event) => (duration = event.currentTarget.duration)}
          onplay={() => (isPlaying = true)}
          onpause={() => (isPlaying = false)}
          class="w-full rounded-lg"
          data-manages-media-credential
          onerror={handleVideoError}
          onloadedmetadata={restorePlayback}
        ></video>
      </button>
      <!-- Custom Controls -->
      <div class="mt-4 space-y-3">
        <!-- Progress bar -->
        <div class="flex items-center gap-3">
          <span class="text-xs text-bambu-gray w-12 text-right">{formatMediaTime(currentTime)}</span>
          <input
            type="range"
            min={0}
            max={duration || 100}
            value={currentTime}
            oninput={handleSeek}
            class="flex-1 h-1 bg-bambu-dark-tertiary rounded-lg appearance-none cursor-pointer
                              [&::-webkit-slider-thumb]:appearance-none [&::-webkit-slider-thumb]:w-3 [&::-webkit-slider-thumb]:h-3
                              [&::-webkit-slider-thumb]:bg-bambu-green [&::-webkit-slider-thumb]:rounded-full
                              [&::-webkit-slider-thumb]:cursor-pointer"
          />
          <span class="text-xs text-bambu-gray w-12">{formatMediaTime(duration)}</span>
        </div>
        <!-- Playback controls -->
        <div class="flex items-center justify-between flex-wrap gap-2">
          <!-- Left: Play controls -->
          <div class="flex items-center gap-2">
            <button
              onclick={skipBackward}
              class="p-2 hover:bg-bambu-dark-tertiary rounded-lg transition-colors"
              title="Skip back 5s"
            >
              <SkipBack class="w-5 h-5 text-bambu-gray" />
            </button>
            <button
              onclick={togglePlay}
              class="p-2 bg-bambu-green hover:bg-bambu-green-dark rounded-lg transition-colors"
            >
              {#if isPlaying}
                <Pause class="w-5 h-5 text-white" />
              {:else}
                <Play class="w-5 h-5 text-white" />
              {/if}
            </button>
            <button
              onclick={skipForward}
              class="p-2 hover:bg-bambu-dark-tertiary rounded-lg transition-colors"
              title="Skip forward 5s"
            >
              <SkipForward class="w-5 h-5 text-bambu-gray" />
            </button>
          </div>
          <!-- Right: Speed control -->
          <div class="flex items-center gap-2">
            <span class="text-sm text-bambu-gray">Speed:</span>
            <div class="flex flex-wrap gap-1">
              {#each SPEED_OPTIONS as speed (speed)}
                <button
                  onclick={() => (playbackRate = speed)}
                  class={`px-2 py-1 text-xs rounded transition-colors ${
                    playbackRate === speed
                      ? 'bg-bambu-green text-white'
                      : 'bg-bambu-dark-tertiary text-bambu-gray hover:bg-bambu-dark-tertiary/80'
                  }`}
                >
                  {speed}x
                </button>
              {/each}
            </div>
          </div>
        </div>
      </div>
    </div>
  </div>
  <!-- Timelapse Editor Modal -->
  {#if showEditor && archiveId}
    <TimelapseEditorModal
      {archiveId}
      timelapseSrc={src}
      onClose={() => (showEditor = false)}
      onSave={onEdit}
    />
  {/if}
</Dialog>
