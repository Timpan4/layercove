import i18n, { type BackendModule, type ResourceKey } from 'i18next';
import LanguageDetector from 'i18next-browser-languagedetector';
import en from './locales/en';

export const availableLanguages = [
  { code: 'en', name: 'English', nativeName: 'English' },
  { code: 'de', name: 'German', nativeName: 'Deutsch' },
  { code: 'es', name: 'Spanish', nativeName: 'Español' },
  { code: 'fr', name: 'French', nativeName: 'Français' },
  { code: 'ja', name: 'Japanese', nativeName: '日本語' },
  { code: 'it', name: 'Italian', nativeName: 'Italiano' },
  { code: 'ko', name: 'Korean', nativeName: '한국어' },
  { code: 'pt-BR', name: 'Portuguese (Brazil)', nativeName: 'Português (Brasil)' },
  { code: 'zh-CN', name: 'Chinese (Simplified)', nativeName: '简体中文' },
  { code: 'zh-TW', name: 'Chinese (Traditional)', nativeName: '繁體中文' },
  { code: 'tr', name: 'Turkish', nativeName: 'Türkçe' },
];

const SUPPORTED_LNGS = availableLanguages.map(({ code }) => code);
const APPLIANCE_CONSUMED_KEY = 'bambuddy_appliance_locale_consumed';
const dictionaries = import.meta.glob<ResourceKey>(['./locales/*.ts', '!./locales/en.ts'], {
  import: 'default',
});

// Normalize each preference before i18next looks for exact matches. Otherwise
// the HTML default "en" wins over a higher-priority regional tag like "de-AT".
function dictionaryCode(code: string) {
  try {
    const locale = new Intl.Locale(code.replaceAll('_', '-'));
    if (locale.language === 'zh') return locale.maximize().script === 'Hant' ? 'zh-TW' : 'zh-CN';
    if (locale.language === 'pt') return 'pt-BR';
    return locale.language;
  } catch {
    return code;
  }
}

// Let i18next load and cache dictionaries for both startup and changeLanguage.
export const i18nReady = i18n
  .use(LanguageDetector)
  .use<BackendModule>({
    type: 'backend',
    init() {},
    read(language, _namespace, done) {
      const load = dictionaries[`./locales/${language}.ts`];
      if (!load) return done(new Error(`Unknown locale ${language}`), false);
      load().then((translation) => done(null, translation), (error) => done(error, false));
    },
  })
  .init({
    resources: { en: { translation: en } },
    partialBundledLanguages: true,
    fallbackLng: 'en',
    supportedLngs: SUPPORTED_LNGS,

    detection: {
      // Order of detection methods
      order: ['localStorage', 'navigator', 'htmlTag'],
      convertDetectedLanguage: dictionaryCode,
      // Key to use in localStorage
      lookupLocalStorage: 'bambutrack_language',
      // Cache user language
      caches: ['localStorage'],
    },

    interpolation: {
      escapeValue: false, // Svelte escapes interpolated text
    },
  })
  .then(applyApplianceLocale);

/**
 * Bambuddy Appliance hook: on the first SPA load after the firstboot wizard
 * runs, /api/v1/system/appliance returns the locale the user picked. We
 * apply it once (gated by a localStorage flag) and stop. On non-appliance
 * installs the endpoint either 404s or returns nulls — silent no-op.
 *
 * This runs AFTER i18n.init so the LanguageDetector has already populated a
 * default; we override that default exactly once for fresh appliances. The
 * appliance is then "consumed" and the language picker is the only way to
 * change locale going forward (the wizard ran once; future intent comes from
 * the running UI).
 */
function applyApplianceLocale() {
  if (typeof window === 'undefined' || !window.localStorage) return;
  const storage = window.localStorage;
  if (typeof storage.getItem !== 'function' || typeof storage.setItem !== 'function') return;
  if (storage.getItem(APPLIANCE_CONSUMED_KEY)) return;

  fetch('/api/v1/system/appliance')
    .then((r) => (r.ok ? r.json() : null))
    .then(async (data) => {
      if (!data || typeof data.locale !== 'string') return;
      const language = dictionaryCode(data.locale);
      if (!SUPPORTED_LNGS.includes(language)) return;
      await i18n.changeLanguage(language);
      if (i18n.resolvedLanguage === language) storage.setItem(APPLIANCE_CONSUMED_KEY, '1');
    })
    .catch(() => {
      // Endpoint absent or unreachable — non-appliance install or dev environment.
      // Leave the detector's choice in place.
    });
}

export default i18n;
