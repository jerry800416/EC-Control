export const supportedLanguages = ["en", "zh-TW", "zh-CN"] as const;

export type Language = (typeof supportedLanguages)[number];

export interface LanguageOption {
  code: Language;
  label: string;
  nativeLabel: string;
}

export type TranslationParams = Record<string, unknown>;

export function isLanguage(value: unknown): value is Language {
  return (
    typeof value === "string" &&
    supportedLanguages.includes(value as Language)
  );
}
