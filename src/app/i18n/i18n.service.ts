import { Injectable, Signal, signal } from "@angular/core";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  isLanguage,
  Language,
  LanguageOption,
  TranslationParams,
} from "./i18n.types";
import { translations, TranslationDictionary } from "./translations";

@Injectable({ providedIn: "root" })
export class I18nService {
  private readonly languageSignal = signal<Language>("en");

  readonly currentLanguage: Signal<Language> =
    this.languageSignal.asReadonly();

  readonly languages: readonly LanguageOption[] = [
    { code: "en", label: "English", nativeLabel: "English" },
    { code: "zh-TW", label: "繁體中文", nativeLabel: "繁體中文" },
    { code: "zh-CN", label: "简体中文", nativeLabel: "简体中文" },
  ];

  constructor() {
    this.restoreLanguage();
    this.listenForLanguageChanges();
  }

  translate(key: string, params?: TranslationParams): string {
    const dictionary = translations[this.currentLanguage()] as Record<
      string,
      string
    > & TranslationDictionary;
    const translation = dictionary[key];

    if (typeof translation !== "string") {
      return key;
    }

    if (!params) {
      return translation;
    }

    return translation.replace(
      /\{\{\s*([^{}\s]+)\s*\}\}|\{\s*([^{}\s]+)\s*\}/g,
      (
        placeholder: string,
        doubleBraceName: string | undefined,
        singleBraceName: string | undefined
      ) => {
        const parameterName = doubleBraceName ?? singleBraceName;

        if (!parameterName) {
          return placeholder;
        }

        if (!Object.prototype.hasOwnProperty.call(params, parameterName)) {
          return placeholder;
        }

        const value = params[parameterName];
        return value === null || value === undefined
          ? placeholder
          : String(value);
      }
    );
  }

  setLanguage(language: string): void {
    const selectedLanguage: Language = isLanguage(language) ? language : "en";

    this.applyLanguage(selectedLanguage);
    this.invokeSafely("local_storage", {
      function: "save",
      option: "language",
      value: selectedLanguage,
    });
    this.invokeSafely("set_language", { language: selectedLanguage });
  }

  private restoreLanguage(): void {
    try {
      void invoke<unknown>("local_storage", {
        function: "get",
        option: "language",
        value: "",
      })
        .then((value) => {
          const selectedLanguage =
            typeof value === "string" && isLanguage(value) ? value : "en";
          this.applyLanguage(selectedLanguage);
          this.invokeSafely("set_language", { language: selectedLanguage });
        })
        .catch(() => {
          this.applyLanguage("en");
        });
    } catch {
      this.applyLanguage("en");
    }
  }

  private applyLanguage(language: Language): void {
    this.languageSignal.set(language);

    if (typeof document !== "undefined") {
      document.documentElement.lang = language;
    }
  }

  private listenForLanguageChanges(): void {
    try {
      void listen<string>("language-changed", (event) => {
        if (isLanguage(event.payload)) {
          this.applyLanguage(event.payload);
        }
      });
    } catch {
      return;
    }
  }

  private invokeSafely(
    command: string,
    args: Record<string, string>
  ): void {
    try {
      void invoke(command, args).catch(() => undefined);
    } catch {
      return;
    }
  }
}
