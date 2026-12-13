<script lang="ts">
  import { parsePositiveInteger, resolveWorkbenchSource } from '../../features/slicer-workbench/source';
  import { url } from '../router';
  import ErrorState from './slicer/ErrorState.svelte';
  import Workbench from './slicer/Workbench.svelte';
  const navigate = (path: string) => history.pushState(null, '', path);
  const searchParams = $derived($url.searchParams);
  const source = $derived(resolveWorkbenchSource(searchParams));
  const initialJobId = $derived(parsePositiveInteger(searchParams.get('job')));
  const backPath = $derived(source?.kind === 'archive' ? '/archives' : '/files');
</script>

{#if !source}
  <ErrorState
    message="Choose exactly one accessible archive or library model."
    onBack={() => navigate('/files')}
  />
{:else}
  {#key `${source.kind}:${source.id}`}
    <Workbench {source} {initialJobId} onBack={() => navigate(backPath)} />
  {/key}
{/if}
