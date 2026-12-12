<script lang="ts">
  import type { PrinterDiagnosticResult } from '../../../api/client';
  import DiagnosticChecklist from '../fleet/DiagnosticChecklist.svelte';

  let { result }: { result: PrinterDiagnosticResult } = $props();
</script>

<DiagnosticChecklist {result} />
