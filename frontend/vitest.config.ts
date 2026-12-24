import { defineConfig } from 'vitest/config';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { availableParallelism } from 'node:os';
import path from 'path';

export default defineConfig({
  plugins: [svelte()],
  test: {
    globals: true,
    environment: 'jsdom',
    environmentOptions: {
      jsdom: {
        url: 'http://localhost:3000',
      },
    },
    setupFiles: ['./src/__tests__/setup.ts'],
    testTimeout: 10000,
    // Every worker holds its own jsdom and module graph. On 16 threads, eight
    // finish sooner than Vitest's default of 15 and use a third less memory.
    maxWorkers: Math.max(1, Math.min(8, availableParallelism() - 1)),
    include: ['src/**/*.{test,spec}.{js,mjs,cjs,ts,mts,cts,svelte.ts}'],
    coverage: {
      provider: 'v8',
      reporter: ['text', 'json', 'html'],
      include: ['src/**/*.{ts,svelte}'],
      exclude: [
        'src/**/*.test.ts',
        'src/**/*.spec.ts',
        'src/**/*.test.svelte.ts',
        'src/**/*.spec.svelte.ts',
        'src/__tests__/**',
        'src/svelte/main.ts',
        'src/vite-env.d.ts',
      ],
    },
  },
  resolve: {
    conditions: ['browser'],
    alias: {
      '@': path.resolve(__dirname, './src'),
    },
  },
});
