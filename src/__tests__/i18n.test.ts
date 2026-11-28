import { describe, expect, it } from 'vitest';
import { en } from '../i18n/en';
import { uk } from '../i18n/uk';
import { ru } from '../i18n/ru';

function collectKeys(obj: Record<string, unknown>, prefix = ''): string[] {
  const keys: string[] = [];
  for (const [k, v] of Object.entries(obj)) {
    const path = prefix ? `${prefix}.${k}` : k;
    if (v && typeof v === 'object' && !Array.isArray(v)) {
      keys.push(...collectKeys(v as Record<string, unknown>, path));
    } else {
      keys.push(path);
    }
  }
  return keys.sort();
}

describe('i18n dictionaries', () => {
  it('en, uk, and ru share the exact same translation key set', () => {
    const enKeys = collectKeys(en as unknown as Record<string, unknown>);
    const ukKeys = collectKeys(uk as unknown as Record<string, unknown>);
    const ruKeys = collectKeys(ru as unknown as Record<string, unknown>);

    expect(ukKeys).toEqual(enKeys);
    expect(ruKeys).toEqual(enKeys);
    expect(enKeys.length).toBeGreaterThan(50);
  });
});
