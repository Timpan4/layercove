/** Report the first unmet rule in the same order as the Rust password validator. */
export type PasswordRequirementKey =
  | 'tooShort'
  | 'needsUppercase'
  | 'needsLowercase'
  | 'needsDigit'
  | 'needsSpecial';

export function checkPasswordComplexity(password: string): PasswordRequirementKey | null {
  if (Array.from(password).length < 8) return 'tooShort';
  if (!/[A-Z]/.test(password)) return 'needsUppercase';
  if (!/[a-z]/.test(password)) return 'needsLowercase';
  if (!/\d/.test(password)) return 'needsDigit';
  if (!/[^A-Za-z0-9]/.test(password)) return 'needsSpecial';
  return null;
}
