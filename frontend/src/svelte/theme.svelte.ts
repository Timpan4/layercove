import { preferences } from '../utils/browserStorage';
import { MediaQuery } from 'svelte/reactivity';
import { api, type AppSettings } from '../api/client';
import { auth } from './auth.svelte';
import { queryClient } from './pages/fleet/queries.svelte';

const modes = ['dark', 'light', 'system'] as const;
const styles = ['classic', 'glow', 'vibrant'] as const;
const lightBackgrounds = ['neutral', 'warm', 'cool'] as const;
const darkBackgrounds = [...lightBackgrounds, 'oled', 'slate', 'forest'] as const;
const accents = ['green', 'teal', 'blue', 'orange', 'purple', 'red'] as const;
const systemDark = new MediaQuery('(prefers-color-scheme: dark)');

export type ThemeMode = (typeof modes)[number];
export type ThemeStyle = AppSettings['dark_style'];
export type DarkBackground = AppSettings['dark_background'];
export type LightBackground = AppSettings['light_background'];
export type ThemeAccent = AppSettings['dark_accent'];

function saved<T extends string>(key: string, values: readonly T[], fallback: T): T {
  const value = preferences.getItem(key) ?? (key === 'theme-mode' && preferences.getItem('theme'));
  return values.find((item) => item === value) ?? fallback;
}

class Theme {
  mode = $state(saved('theme-mode', modes, 'dark'));
  kiosk = $state(false);
  resolvedMode = $derived.by(() => {
    if (this.kiosk) return 'dark';
    if (this.mode !== 'system') return this.mode;
    return systemDark.current ? 'dark' : 'light';
  });
  darkStyle = $state(saved('dark-style', styles, 'vibrant'));
  darkBackground = $state(saved('dark-background', darkBackgrounds, 'cool'));
  darkAccent = $state(saved('dark-accent', accents, 'green'));
  lightStyle = $state(saved('light-style', styles, 'classic'));
  lightBackground = $state(saved('light-background', lightBackgrounds, 'neutral'));
  lightAccent = $state(saved('light-accent', accents, 'green'));
  settings = $state.raw<AppSettings>();
  settingsReady = $state(false);
  wordmark = $derived(
    this.resolvedMode === 'dark' ? '/img/layercove-wordmark-light.svg' : '/img/layercove-wordmark-dark.svg',
  );
}

export const theme = new Theme();

export function setTheme(mode: ThemeMode) {
  theme.mode = mode;
}

export function toggleMode() {
  setTheme(modes[(modes.indexOf(theme.mode) + 1) % modes.length]);
}

let revision = 0;
export async function refreshSettings() {
  const request = ++revision;
  if (!auth.ready) {
    theme.settings = undefined;
    return;
  }
  try {
    const data = await queryClient.fetchQuery({
      queryKey: ['settings'],
      queryFn: api.getSettings,
      staleTime: 0,
      retry: false,
    });
    if (request !== revision || !auth.ready) return;
    theme.settings = data;
    if (styles.includes(data.dark_style)) theme.darkStyle = data.dark_style;
    if (styles.includes(data.light_style)) theme.lightStyle = data.light_style;
    if (darkBackgrounds.includes(data.dark_background)) theme.darkBackground = data.dark_background;
    if (lightBackgrounds.includes(data.light_background)) theme.lightBackground = data.light_background;
    if (accents.includes(data.dark_accent)) theme.darkAccent = data.dark_accent;
    if (accents.includes(data.light_accent)) theme.lightAccent = data.light_accent;
  } catch {
    // Settings may be unavailable to a delegated account. Keep the local palette.
  } finally {
    if (request === revision) theme.settingsReady = true;
  }
}

export function syncTheme(session: () => number) {
  $effect(() => {
    session();
    theme.settings = undefined;
    theme.settingsReady = false;
    void refreshSettings();
    return () => {
      revision++;
    };
  });
  $effect(() => {
    const root = document.documentElement;
    const dark = theme.resolvedMode === 'dark';
    root.classList.remove(
      ...styles.map((v) => 'style-' + v),
      ...accents.map((v) => 'accent-' + v),
      ...darkBackgrounds.map((v) => 'bg-' + v),
    );
    root.classList.toggle('dark', dark);
    root.classList.add(
      'style-' + (dark ? theme.darkStyle : theme.lightStyle),
      'bg-' + (dark ? theme.darkBackground : theme.lightBackground),
      'accent-' + (dark ? theme.darkAccent : theme.lightAccent),
    );
    preferences.setItem('theme-mode', theme.mode);
    preferences.removeItem('theme');
    preferences.setItem('dark-style', theme.darkStyle);
    preferences.setItem('dark-background', theme.darkBackground);
    preferences.setItem('dark-accent', theme.darkAccent);
    preferences.setItem('light-style', theme.lightStyle);
    preferences.setItem('light-background', theme.lightBackground);
    preferences.setItem('light-accent', theme.lightAccent);
  });
}
