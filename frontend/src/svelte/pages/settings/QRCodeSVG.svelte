<script lang="ts">
  import qrcode from 'qrcode-generator';

  let { value, size }: { value: string; size: number } = $props();
  const code = $derived.by(() => {
    const qr = qrcode(0, 'M');
    qr.addData(value);
    qr.make();
    const count = qr.getModuleCount();
    let path = '';
    for (let y = 0; y < count; y++) {
      for (let x = 0; x < count; x++) {
        if (qr.isDark(y, x)) path += `M${x},${y}h1v1h-1z`;
      }
    }
    return { path, count };
  });
</script>

<svg
  width={size}
  height={size}
  viewBox={`-4 -4 ${code.count + 8} ${code.count + 8}`}
  shape-rendering="crispEdges"
>
  <path d={code.path} fill="black" />
</svg>
