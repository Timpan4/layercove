import { readable } from 'svelte/store';
import i18n from '../i18n';

export const t = readable(i18n.getFixedT(i18n.language), (set) => {
  function update(language: string) {
    document.documentElement.lang = i18n.resolvedLanguage ?? language;
    set(i18n.getFixedT(language));
  }
  update(i18n.language);
  i18n.on('languageChanged', update);
  return () => i18n.off('languageChanged', update);
});
