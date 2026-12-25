import { describe, it, expect } from 'vitest';
import { computeInventoryFill } from '../../utils/amsHelpers';

describe('inventoryFill calculation', () => {
  it('returns 100% for brand new spool with weight_used = 0', () => {
    expect(computeInventoryFill({ label_weight: 1000, weight_used: 0 })).toBe(100);
  });

  it('returns null for brand new spool with weight_used = null', () => {
    // weight_used null means "never tracked" — we can't compute fill
    expect(computeInventoryFill({ label_weight: 1000, weight_used: null })).toBeNull();
  });

  it('returns correct percentage for partially used spool', () => {
    expect(computeInventoryFill({ label_weight: 1000, weight_used: 250 })).toBe(75);
  });

  it('returns 0% for fully used spool', () => {
    expect(computeInventoryFill({ label_weight: 1000, weight_used: 1000 })).toBe(0);
  });

  it('returns 0% when weight_used exceeds label_weight', () => {
    // Math.max(0, ...) prevents negative fill
    expect(computeInventoryFill({ label_weight: 1000, weight_used: 1200 })).toBe(0);
  });

  it('returns null when no spool data', () => {
    expect(computeInventoryFill(null)).toBeNull();
  });

  it('returns null when label_weight is 0', () => {
    expect(computeInventoryFill({ label_weight: 0, weight_used: 0 })).toBeNull();
  });

  it('rounds to nearest integer', () => {
    // 1000 - 333 = 667, 667/1000 = 66.7 → 67
    expect(computeInventoryFill({ label_weight: 1000, weight_used: 333 })).toBe(67);
  });
});
