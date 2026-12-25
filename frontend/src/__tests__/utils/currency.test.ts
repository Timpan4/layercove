import { describe, it, expect } from 'vitest';
import { getCurrencySymbol } from '../../utils/currency';

describe('getCurrencySymbol', () => {
  it('returns the code itself for unknown currencies', () => {
    expect(getCurrencySymbol('XYZ')).toBe('XYZ');
  });

  it('is case-insensitive', () => {
    expect(getCurrencySymbol('usd')).toBe('$');
    expect(getCurrencySymbol('eur')).toBe('€');
  });
});
