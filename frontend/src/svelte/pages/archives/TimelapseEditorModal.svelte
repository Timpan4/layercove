<script lang="ts">
  import {
    Trash2,
    Upload,
    X,
    Film,
    Loader2,
    Play,
    Save,
    Pause,
    Scissors,
    Gauge,
    Music,
    Volume2,
    VolumeX,
  } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import { t } from '../../i18n';
  import { showToast } from '../../toast.svelte';
  import { queryClient, createQuery, createMutation } from '../fleet/queries.svelte';
  import Button from '../../Button.svelte';
  import Dialog from './Dialog.svelte';
  import { onDestroy } from 'svelte';
  import { formatMediaTime } from '../../../utils/date';
  interface TimelapseEditorModalProps {
    archiveId: number;
    timelapseSrc: string;
    onClose: () => void;
    onSave?: () => void;
  }

  const SPEED_OPTIONS = [0.25, 0.5, 0.75, 1, 1.5, 2, 3, 4];
  let { archiveId, timelapseSrc, onClose, onSave }: TimelapseEditorModalProps = $props();
  let videoRef = $state<HTMLVideoElement>();
  let audioRef = $state<HTMLAudioElement>();
  let isPlaying = $state(false);
  let currentTime = $state(0);
  let duration = $state(0);
  let trimStart = $state(0);
  let trimEnd = $state(0);
  let speed = $state(1);
  let audioFile = $state<File | null>(null);
  let audioUrl = $state<string | null>(null);
  let audioVolume = $state(0.8);
  let audioMuted = $state(false);

  const videoInfoQuery = createQuery(() => ({
    queryKey: ['timelapse-info', archiveId],
    queryFn: () => api.getTimelapseInfo(archiveId),
  }));
  const videoInfo = $derived(videoInfoQuery.data);
  const isLoadingInfo = $derived(videoInfoQuery.current.isLoading);

  const thumbnailDataQuery = createQuery(() => ({
    queryKey: ['timelapse-thumbnails', archiveId],
    queryFn: () => api.getTimelapseThumbnails(archiveId, 15),
  }));
  const thumbnailData = $derived(thumbnailDataQuery.data);

  const processMutation = createMutation({
    mutationFn: () =>
      api.processTimelapse(
        archiveId,
        {
          trimStart,
          trimEnd,
          speed,
          saveMode: 'replace',
        },
        audioFile || undefined,
      ),
    onSuccess: (data) => {
      void queryClient.invalidateQueries({ queryKey: ['timelapse-info', archiveId] });
      void queryClient.invalidateQueries({ queryKey: ['timelapse-thumbnails', archiveId] });
      showToast(data.message, 'success');
      onSave?.();
      onClose();
    },
    onError: (error: Error) => {
      showToast(error.message || 'Processing failed', 'error');
    },
  });
  $effect(() => {
    if (videoInfo?.duration && trimEnd === 0) {
      trimEnd = videoInfo.duration;
    }
  });
  $effect(() => {
    const video = videoRef;
    if (!video) return;

    const handleTimeUpdate = () => {
      const time = video.currentTime;
      currentTime = time;

      // Loop within trim region
      if (time >= trimEnd) {
        video.currentTime = trimStart;
      }
    };

    const handleDurationChange = () => {
      duration = video.duration;
      if (trimEnd === 0) {
        trimEnd = video.duration;
      }
    };

    const handlePlay = () => (isPlaying = true);
    const handlePause = () => (isPlaying = false);

    video.addEventListener('timeupdate', handleTimeUpdate);
    video.addEventListener('durationchange', handleDurationChange);
    video.addEventListener('play', handlePlay);
    video.addEventListener('pause', handlePause);

    return () => {
      video.removeEventListener('timeupdate', handleTimeUpdate);
      video.removeEventListener('durationchange', handleDurationChange);
      video.removeEventListener('play', handlePlay);
      video.removeEventListener('pause', handlePause);
    };
  });
  $effect(() => {
    const audio = audioRef;
    const video = videoRef;
    if (!audio || !video || !audioUrl) return;

    audio.currentTime = video.currentTime;
    audio.playbackRate = video.playbackRate;

    if (isPlaying && !audioMuted) {
      audio.play().catch(() => {});
    } else {
      audio.pause();
    }
  });
  $effect(() => {
    if (audioRef) {
      audioRef.volume = audioMuted ? 0 : audioVolume;
    }
  });
  $effect(() => {
    if (videoRef) {
      videoRef.playbackRate = speed;
    }
    if (audioRef) {
      audioRef.playbackRate = speed;
    }
  });
  const togglePlay = () => {
    const video = videoRef;
    if (!video) return;

    if (isPlaying) {
      video.pause();
    } else {
      // Start from trim start if before it
      if (video.currentTime < trimStart) {
        video.currentTime = trimStart;
      }
      video.play().catch((error) => showToast(error.message, 'error'));
    }
  };

  const handleSeek = (time: number) => {
    const video = videoRef;
    if (!video) return;
    video.currentTime = Math.max(trimStart, Math.min(trimEnd, time));
  };

  const handleAudioUpload = (e: Event & { currentTarget: HTMLInputElement }) => {
    const file = e.currentTarget.files?.[0];
    if (!file) return;

    // Cleanup previous URL
    if (audioUrl) {
      URL.revokeObjectURL(audioUrl);
    }

    audioFile = file;
    audioUrl = URL.createObjectURL(file);
  };

  const removeAudio = () => {
    if (audioUrl) {
      URL.revokeObjectURL(audioUrl);
    }
    audioFile = null;
    audioUrl = null;
  };
  const trimmedDuration = $derived(trimEnd - trimStart);
  const outputDuration = $derived(trimmedDuration / speed);

  onDestroy(() => {
    if (audioUrl) URL.revokeObjectURL(audioUrl);
  });
</script>

<Dialog label={'Edit Timelapse'} {onClose}>
  {#if isLoadingInfo}
    <div class="flex items-center gap-3 text-white">
      <Loader2 class="w-6 h-6 animate-spin" /> Loading video info...
    </div>
  {:else}
    <div
      class="relative bg-bambu-dark-secondary rounded-xl max-w-5xl w-full mx-4 max-h-[90vh] overflow-hidden flex flex-col"
    >
      <!-- Header -->
      <div class="flex items-center justify-between p-4 border-b border-bambu-dark-tertiary shrink-0">
        <h3 class="text-lg font-semibold text-white flex items-center gap-2">
          <Film class="w-5 h-5 text-bambu-green" />
          Edit Timelapse
        </h3>
        <div class="flex items-center gap-2">
          <Button
            variant="primary"
            size="sm"
            onclick={() => processMutation.mutate()}
            disabled={processMutation.isPending || trimEnd <= trimStart}
          >
            {#if processMutation.isPending}
              <Loader2 class="w-4 h-4 animate-spin" />
              Processing...
            {:else}
              <Save class="w-4 h-4" />
              Save
            {/if}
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
      <!-- Content -->
      <div class="flex-1 overflow-y-auto p-4 space-y-4">
        <!-- Video Preview -->
        <div class="relative">
          <!-- svelte-ignore a11y_media_has_caption (silent printer timelapse) -->
          <video bind:this={videoRef} src={timelapseSrc} class="w-full rounded-lg bg-black" muted={!!audioUrl}
          ></video>
          <!-- Play overlay -->
          {#if !isPlaying}
            <button
              onclick={togglePlay}
              class="absolute inset-0 flex items-center justify-center bg-black/30 hover:bg-black/40 transition-colors"
            >
              <div class="p-4 bg-bambu-green rounded-full"><Play class="w-8 h-8 text-white" /></div>
            </button>
          {/if}
          <!-- Hidden audio element for music overlay preview -->
          {#if audioUrl}
            <audio bind:this={audioRef} src={audioUrl} loop></audio>
          {/if}
        </div>
        <!-- Timeline with Thumbnails -->
        <div class="space-y-2">
          <div class="flex items-center gap-2 text-sm text-bambu-gray">
            <Scissors class="w-4 h-4" />
            <span>Trim</span>
            <span class="ml-auto">
              {formatMediaTime(trimStart)} - {formatMediaTime(trimEnd)} ({formatMediaTime(trimmedDuration)})
            </span>
          </div>
          <!-- Thumbnail strip -->
          <div class="relative h-16 bg-bambu-dark rounded-lg overflow-hidden">
            <!-- Thumbnails background -->
            <div class="absolute inset-0 flex">
              {#each thumbnailData?.thumbnails as thumb}
                <div
                  class="flex-1 bg-cover bg-center"
                  style:background-image={`url(data:image/jpeg;base64,${thumb})`}
                ></div>
              {/each}
            </div>
            <!-- Trim overlay - grayed out areas -->
            <div
              class="absolute inset-y-0 left-0 bg-black/60"
              style:width={`${(trimStart / duration) * 100}%`}
            ></div>
            <div
              class="absolute inset-y-0 right-0 bg-black/60"
              style:width={`${((duration - trimEnd) / duration) * 100}%`}
            ></div>
            <!-- Selected region border -->
            <div
              class="absolute inset-y-0 border-2 border-bambu-green"
              style:left={`${(trimStart / duration) * 100}%`}
              style:right={`${((duration - trimEnd) / duration) * 100}%`}
            ></div>
            <!-- Current time indicator -->
            <div
              class="absolute top-0 bottom-0 w-0.5 bg-white shadow-lg"
              style:left={`${(currentTime / duration) * 100}%`}
            ></div>
            <!-- Trim handles -->
            <input
              type="range"
              min={0}
              max={duration}
              step={0.1}
              value={trimStart}
              oninput={(e) => {
                const val = parseFloat(e.currentTarget.value);
                if (val < trimEnd - 1) {
                  trimStart = val;
                  if (videoRef && videoRef.currentTime < val) {
                    videoRef.currentTime = val;
                  }
                }
              }}
              class="absolute inset-0 w-full opacity-0 cursor-ew-resize"
              style:clip-path={'inset(0 50% 0 0)'}
            />
            <input
              type="range"
              min={0}
              max={duration}
              step={0.1}
              value={trimEnd}
              oninput={(e) => {
                const val = parseFloat(e.currentTarget.value);
                if (val > trimStart + 1) {
                  trimEnd = val;
                }
              }}
              class="absolute inset-0 w-full opacity-0 cursor-ew-resize"
              style:clip-path={'inset(0 0 0 50%)'}
            />
          </div>
          <!-- Playback scrubber -->
          <input
            type="range"
            min={0}
            max={duration}
            step={0.1}
            value={currentTime}
            oninput={(e) => handleSeek(parseFloat(e.currentTarget.value))}
            class="w-full h-1 bg-bambu-dark-tertiary rounded-lg appearance-none cursor-pointer
                          [&::-webkit-slider-thumb]:appearance-none [&::-webkit-slider-thumb]:w-3 [&::-webkit-slider-thumb]:h-3
                          [&::-webkit-slider-thumb]:bg-bambu-green [&::-webkit-slider-thumb]:rounded-full
                          [&::-webkit-slider-thumb]:cursor-pointer"
          />
          <!-- Play controls -->
          <div class="flex items-center justify-center gap-2">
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
          </div>
        </div>
        <!-- Speed Control -->
        <div class="space-y-2">
          <div class="flex items-center gap-2 text-sm text-bambu-gray">
            <Gauge class="w-4 h-4" />
            <span>Speed</span>
            <span class="ml-auto">{speed}x (output: {formatMediaTime(outputDuration)})</span>
          </div>
          <div class="flex flex-wrap gap-1">
            {#each SPEED_OPTIONS as s (s)}
              <button
                onclick={() => (speed = s)}
                class={`flex-1 px-2 py-2 text-sm rounded transition-colors ${
                  speed === s
                    ? 'bg-bambu-green text-white'
                    : 'bg-bambu-dark text-bambu-gray hover:bg-bambu-dark-tertiary'
                }`}
              >
                {s}x
              </button>
            {/each}
          </div>
        </div>
        <!-- Audio Upload -->
        <div class="space-y-2">
          <div class="flex items-center gap-2 text-sm text-bambu-gray">
            <Music class="w-4 h-4" />
            <span>Music Overlay</span>
          </div>
          {#if audioFile}
            <div class="flex items-center gap-3 p-3 bg-bambu-dark rounded-lg">
              <Music class="w-5 h-5 text-bambu-green" />
              <div class="flex-1 min-w-0">
                <p class="text-sm text-white truncate">{audioFile.name}</p>
                <p class="text-xs text-bambu-gray">{(audioFile.size / 1024 / 1024).toFixed(1)} MB</p>
              </div>
              <!-- Volume control -->
              <button
                onclick={() => (audioMuted = !audioMuted)}
                class="p-2 hover:bg-bambu-dark-tertiary rounded transition-colors"
              >
                {#if audioMuted}
                  <VolumeX class="w-4 h-4 text-bambu-gray" />
                {:else}
                  <Volume2 class="w-4 h-4 text-bambu-green" />
                {/if}
              </button>
              <input
                type="range"
                min={0}
                max={1}
                step={0.1}
                value={audioVolume}
                oninput={(e) => (audioVolume = parseFloat(e.currentTarget.value))}
                class="w-20 h-1 bg-bambu-dark-tertiary rounded-lg appearance-none cursor-pointer
                                  [&::-webkit-slider-thumb]:appearance-none [&::-webkit-slider-thumb]:w-3 [&::-webkit-slider-thumb]:h-3
                                  [&::-webkit-slider-thumb]:bg-bambu-green [&::-webkit-slider-thumb]:rounded-full"
              />
              <button
                onclick={removeAudio}
                class="p-2 hover:bg-red-100 dark:hover:bg-red-500/20 rounded transition-colors"
              >
                <Trash2 class="w-4 h-4 text-red-600 dark:text-red-400" />
              </button>
            </div>
          {:else}
            <label
              class="flex flex-col items-center justify-center gap-2 p-6 border-2 border-dashed border-bambu-dark-tertiary rounded-lg cursor-pointer hover:border-bambu-green/50 transition-colors"
            >
              <Upload class="w-8 h-8 text-bambu-gray" />
              <span class="text-sm text-bambu-gray">Drop audio file or click to upload</span>
              <span class="text-xs text-bambu-gray/60">MP3, WAV, M4A, AAC, OGG</span>
              <input
                type="file"
                accept=".mp3,.wav,.m4a,.aac,.ogg,audio/*"
                onchange={handleAudioUpload}
                class="hidden"
              />
            </label>
          {/if}
        </div>
        <!-- Summary -->
        <div class="p-3 bg-bambu-dark rounded-lg text-sm space-y-1">
          <p class="text-bambu-gray">
            <span class="text-white">Original:</span>
            {formatMediaTime(duration)} @ {videoInfo?.width}x{videoInfo?.height}
          </p>
          <p class="text-bambu-gray">
            <span class="text-white">Output:</span>
            {formatMediaTime(outputDuration)} @ {speed}x speed
            {audioFile && ` + music overlay`}
          </p>
        </div>
      </div>
      <!-- Processing overlay -->
      {#if processMutation.isPending}
        <div class="absolute inset-0 bg-black/80 flex flex-col items-center justify-center gap-4">
          <Loader2 class="w-12 h-12 text-bambu-green animate-spin" />
          <p class="text-white text-lg">Processing timelapse...</p>
          <p class="text-bambu-gray text-sm">This may take a few moments</p>
        </div>
      {/if}
    </div>
  {/if}
</Dialog>
