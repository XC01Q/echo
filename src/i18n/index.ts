import type { UiLanguage } from '../types/echo';
import { en, type TranslationDict } from './en';
import { uk } from './uk';
import { ru } from './ru';

export const translations: Record<UiLanguage, TranslationDict> = {
  en,
  uk,
  ru,
};

export function getTranslator(lang: UiLanguage): TranslationDict {
  return translations[lang] ?? en;
}

export type { TranslationDict };
