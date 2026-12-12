<script lang="ts">
  import CameraTokensSection from './settings/CameraTokensSection.svelte';
  import { t } from '../i18n';
</script>

<div class="p-6 max-w-5xl mx-auto">
  <h1 class="text-2xl font-bold text-white mb-2">
    {$t('cameraTokens.title', 'Camera API Tokens')}
  </h1>
  <CameraTokensSection />
</div>
