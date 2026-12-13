import { sponsorPromptApi, type SponsorPromptCheckResponse, getAuthSessionGeneration } from '../api/client';
import { getCurrencySymbol } from '../utils/currency';
import i18n from '../i18n';
import { showPersistentToast } from './toast.svelte';

const TOAST_ID = 'sponsor-prompt';
const SESSION_SHOWN_KEY = 'sponsorPromptShown';

function _num(v: unknown, fallback = 0): number {
  return typeof v === 'number' ? v : fallback;
}

function _str(v: unknown, fallback = ''): string {
  return typeof v === 'string' ? v : fallback;
}

function buildMessage(trigger: SponsorPromptCheckResponse, currencyCode: string): string | null {
  const family = trigger.family;
  const payload = trigger.payload ?? {};
  const threshold = trigger.threshold ?? 0;
  switch (family) {
    case 'prints':
      return i18n.t('sponsors.toastPrints', { count: _num(payload.count, threshold) });
    case 'archives':
      return i18n.t('sponsors.toastArchives', { count: _num(payload.count, threshold) });
    case 'cost': {
      const total = _num(payload.total, threshold);
      const symbol = getCurrencySymbol(currencyCode);
      return i18n.t('sponsors.toastCost', { total: `${symbol}${total}` });
    }
    case 'anniversary':
      return i18n.t('sponsors.toastAnniversary');
    case 'version-update':
      return i18n.t('sponsors.toastVersionUpdate', { version: _str(payload.to) });
    default:
      return null;
  }
}

export async function checkSponsorPrompt(currency: string) {
  if (sessionStorage.getItem(SESSION_SHOWN_KEY)) return;
  sessionStorage.setItem(SESSION_SHOWN_KEY, '1');
  const generation = getAuthSessionGeneration();
  try {
    const result = await sponsorPromptApi.check();
    if (!result.show || !result.milestone || generation !== getAuthSessionGeneration()) return;
    const message = buildMessage(result, currency);
    if (!message) return;
    showPersistentToast(TOAST_ID, message, 'info', {
      action: {
        label: i18n.t('sponsors.viewSupporters', 'View supporters'),
        href: 'https://bambuddy.cool/sponsors.html?from=app-toast-' + encodeURIComponent(result.milestone),
      },
    });
    await sponsorPromptApi.dismiss(result.milestone);
  } catch {
    // This optional prompt is checked once per browser session.
  }
}
