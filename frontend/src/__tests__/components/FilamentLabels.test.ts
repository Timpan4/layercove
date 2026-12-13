import { describe, it, expect, vi } from 'vitest';
import { http, HttpResponse } from 'msw';
import { server } from '../mocks/server';
import { withEffects } from '../withEffects.svelte';
import { filamentLabels } from '../../svelte/pages/dispatch/filamentLabels.svelte';
import type { Slot } from '../../svelte/pages/dispatch/mapping';

function resolveLabels(slots?: Pick<Slot, 'color' | 'type' | 'tray_info_idx'>[]) {
  const filaments = slots?.map((slot, i) => ({ slot_id: i + 1, used_grams: 1, used_meters: 1, ...slot }));
  return withEffects(() => filamentLabels(() => filaments && { filaments }));
}

describe('filament labels', () => {
  it('handles a missing or empty list', () => {
    expect(resolveLabels()(0)).toBeUndefined();
    expect(resolveLabels([])(0)).toBeUndefined();
  });

  it.each([
    ['Bambu PLA Matte', 'PLA Matte'], ['PolyLite ABS', 'ABS'], ['Bambu PLA-CF', 'PLA-CF'],
    ['PLA', 'PLA'], ['PETG-HF', 'PETG-HF'], ['  Bambu   PLA   Matte  ', 'PLA Matte'],
    ['', null], ['   ', null],
  ])('looks up the material for "%s" without the brand', async (name, hint) => {
    server.use(
      http.get('/api/v1/cloud/builtin-filaments', () => HttpResponse.json([])),
      http.get('/api/v1/cloud/filament-id-map', () => HttpResponse.json({})),
      http.get('/api/v1/inventory/colors/by-material', ({ request }) =>
        HttpResponse.json({ color_name: new URL(request.url).searchParams.get('material') === hint ? 'Correct' : 'Wrong' })),
    );
    const label = resolveLabels([{ type: name, color: '#000000' }]);
    await vi.waitFor(() => expect(label(0)?.colorLabel).toBe('Correct'));
  });

  it('resolves tray_info_idx → sub-brand via the builtin map', async () => {
    server.use(
      http.get('/api/v1/cloud/builtin-filaments', () =>
        HttpResponse.json([{ filament_id: 'GFA01', name: 'Bambu PLA Matte' }]),
      ),
      http.get('/api/v1/cloud/filament-id-map', () => HttpResponse.json({})),
      http.get('/api/v1/inventory/colors/by-material', () =>
        HttpResponse.json({ color_name: 'Charcoal' }),
      ),
    );

    const label = resolveLabels([{ type: 'PLA', color: '#000000', tray_info_idx: 'GFA01' }]);

    await vi.waitFor(() => {
      expect(label(0)?.resolvedName).toBe('Bambu PLA Matte');
      expect(label(0)?.colorLabel).toBe('Charcoal');
    });
  });

  it('prefers the cloud user-preset name over the builtin entry for the same id', async () => {
    // Round 2 contract: same id in both maps → cloud wins because the user-
    // authored name is the more specific label.
    server.use(
      http.get('/api/v1/cloud/builtin-filaments', () =>
        HttpResponse.json([{ filament_id: 'GFA00', name: 'Bambu PLA Basic' }]),
      ),
      http.get('/api/v1/cloud/filament-id-map', () =>
        HttpResponse.json({ GFA00: 'My House PLA' }),
      ),
      http.get('/api/v1/inventory/colors/by-material', () =>
        HttpResponse.json({ color_name: null }),
      ),
    );

    const label = resolveLabels([{ type: 'PLA', color: '#FF0000', tray_info_idx: 'GFA00' }]);

    await vi.waitFor(() => {
      expect(label(0)?.resolvedName).toBe('My House PLA');
    });
  });

  it('falls back to req.type when the SKU is unknown to both maps', async () => {
    server.use(
      http.get('/api/v1/cloud/builtin-filaments', () => HttpResponse.json([])),
      http.get('/api/v1/cloud/filament-id-map', () => HttpResponse.json({})),
      http.get('/api/v1/inventory/colors/by-material', () =>
        HttpResponse.json({ color_name: null }),
      ),
    );

    const label = resolveLabels([{ type: 'PETG-HF', color: '#00FF00', tray_info_idx: 'GFXXX' }]);

    await vi.waitFor(() => {
      expect(label(0)?.resolvedName).toBe('PETG-HF');
    });
  });

  it('falls back colorLabel to getColorName(hex) when the by-material lookup returns null', async () => {
    server.use(
      http.get('/api/v1/cloud/builtin-filaments', () =>
        HttpResponse.json([{ filament_id: 'GFA01', name: 'Bambu PLA Matte' }]),
      ),
      http.get('/api/v1/cloud/filament-id-map', () => HttpResponse.json({})),
      http.get('/api/v1/inventory/colors/by-material', () =>
        HttpResponse.json({ color_name: null }),
      ),
    );

    const label = resolveLabels([{ type: 'PLA', color: '#FF0000', tray_info_idx: 'GFA01' }]);

    await vi.waitFor(() => {
      // Anything non-empty from getColorName is fine; the critical contract
      // is "never returns the empty string / null in the colorLabel".
      expect(label(0)?.colorLabel).toBeTruthy();
      expect(label(0)?.colorLabel).not.toBe('null');
    });
  });

  it('keeps positional alignment across slots with different (hex, material) tuples', async () => {
    // Regression guard for the position-indexed output contract: labels[i]
    // MUST correspond to reqs[i]. If requests completed out-of-order or
    // dedup'd same-hex slots, FilamentMapping would render a PLA Matte
    // Charcoal slot as PLA Basic Black (and vice versa).
    server.use(
      http.get('/api/v1/cloud/builtin-filaments', () =>
        HttpResponse.json([
          { filament_id: 'GFA00', name: 'Bambu PLA Basic' },
          { filament_id: 'GFA01', name: 'Bambu PLA Matte' },
        ]),
      ),
      http.get('/api/v1/cloud/filament-id-map', () => HttpResponse.json({})),
      http.get('/api/v1/inventory/colors/by-material', ({ request }) => {
        const material = new URL(request.url).searchParams.get('material');
        if (material === 'PLA Matte') return HttpResponse.json({ color_name: 'Charcoal' });
        if (material === 'PLA Basic') return HttpResponse.json({ color_name: 'Black' });
        return HttpResponse.json({ color_name: null });
      }),
    );

    const label = resolveLabels([
          { type: 'PLA', color: '#000000', tray_info_idx: 'GFA01' }, // PLA Matte
          { type: 'PLA', color: '#000000', tray_info_idx: 'GFA00' }, // PLA Basic
        ]);

    await vi.waitFor(() => {
      expect(label(0)?.resolvedName).toBe('Bambu PLA Matte');
      expect(label(0)?.colorLabel).toBe('Charcoal');
      expect(label(1)?.resolvedName).toBe('Bambu PLA Basic');
      expect(label(1)?.colorLabel).toBe('Black');
    });
  });

  it('skips the by-material query when the slot has no hex (enabled: !!color)', async () => {
    // Defensive: 3MFs occasionally leave the color attribute blank. The
    // query is gated on truthy color so we don't fire a request that we
    // know can't disambiguate anything.
    let byMaterialCalls = 0;
    server.use(
      http.get('/api/v1/cloud/builtin-filaments', () =>
        HttpResponse.json([{ filament_id: 'GFA01', name: 'Bambu PLA Matte' }]),
      ),
      http.get('/api/v1/cloud/filament-id-map', () => HttpResponse.json({})),
      http.get('/api/v1/inventory/colors/by-material', () => {
        byMaterialCalls += 1;
        return HttpResponse.json({ color_name: null });
      }),
    );

    const label = resolveLabels([{ type: 'PLA', color: '', tray_info_idx: 'GFA01' }]);

    await vi.waitFor(() => {
      // The sub-brand half resolves from the builtin map even without a hex.
      expect(label(0)?.resolvedName).toBe('Bambu PLA Matte');
    });
    expect(byMaterialCalls).toBe(0);
  });
});
