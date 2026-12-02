import { describe, expect, it } from 'vitest';
import { DICTIONARY, translate, type TranslationKey } from './i18n';

describe('i18n dictionary parity', () => {
  it('has identical keys in en and id without empty translations', () => {
    const enKeys = Object.keys(DICTIONARY.en).sort();
    const idKeys = Object.keys(DICTIONARY.id).sort();
    expect(idKeys).toEqual(enKeys);

    for (const key of enKeys as TranslationKey[]) {
      expect(DICTIONARY.en[key].trim().length, `empty en key: ${key}`).toBeGreaterThan(0);
      expect(DICTIONARY.id[key].trim().length, `empty id key: ${key}`).toBeGreaterThan(0);
    }
  });

  it('translates representative keys to English and Indonesian', () => {
    expect(translate('en', 'downloads.title')).toBe('Download Queue');
    expect(translate('id', 'downloads.title')).toBe('Antrean Unduhan');
    expect(translate('en', 'downloads.resume')).toBe('Resume');
    expect(translate('id', 'downloads.resume')).toBe('Lanjutkan');
  });
});
