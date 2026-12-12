import { describe, it, expect } from 'vitest';
import { classifyPrinterStatus } from '../../svelte/pages/fleet/PrintersPageData';

type Status = NonNullable<Parameters<typeof classifyPrinterStatus>[0]>;

describe('FAILED-without-HMS bucketing', () => {
  it('classifies FAILED with no HMS errors as "finished" (post-cancel terminal state, not a problem)', () => {
    const cancelledPrinter: Status = {
      connected: true,
      state: 'FAILED',
      hms_errors: [],
    };
    expect(classifyPrinterStatus(cancelledPrinter)).toBe('finished');
  });

  it('classifies FAILED + active known HMS as "error"', () => {
    const reallyFailedPrinter: Status = {
      connected: true,
      state: 'FAILED',
      hms_errors: [{ code: '0x4057', module: 0x0300, attr: 0x0300_0000, severity: 1 }],
    };
    expect(classifyPrinterStatus(reallyFailedPrinter)).toBe('error');
  });

  it('classifies FAILED + only unknown HMS as "finished" (unknown codes are not "real" problems by our taxonomy)', () => {
    const cancelEcho: Status = {
      connected: true,
      state: 'FAILED',
      hms_errors: [{ code: '0x2001b', module: 0x0C00, attr: 0x0C00_0C00, severity: 1 }], // 0C00_001B not in known set
    };
    expect(classifyPrinterStatus(cancelEcho)).toBe('finished');
  });

  it('classifies PAUSE + uncataloged HMS WITH actions as "error" (#1840: H2C 0500_809C carries actions but isnt in the bundled catalog)', () => {
    const h2cActionableFault: Status = {
      connected: true,
      state: 'PAUSE',
      hms_errors: [{
        code: '0x809c',
        module: 0x0500, attr: 0x0500_809C,
        severity: 3,
        actions: ['IGNORE_RESUME', 'PROBLEM_SOLVED_RESUME'],
      }],
    };
    expect(classifyPrinterStatus(h2cActionableFault)).toBe('error');
  });

  it('classifies FINISH as "finished" (unchanged baseline)', () => {
    const completedPrinter: Status = { connected: true, state: 'FINISH' };
    expect(classifyPrinterStatus(completedPrinter)).toBe('finished');
  });

  it('classifies disconnected printer as "offline" (HMS / state irrelevant)', () => {
    const offline: Status = {
      connected: false,
      state: 'FAILED',
      hms_errors: [{ code: '0x4057', module: 0x0300, attr: 0x0300_0000, severity: 1 }],
    };
    expect(classifyPrinterStatus(offline)).toBe('offline');
  });
});
