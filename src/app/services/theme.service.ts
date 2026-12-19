import { Injectable, computed, signal } from "@angular/core";
import { invoke } from "@tauri-apps/api/core";

export type ThemeMode = "dark" | "light" | "system";
export type ResolvedTheme = "dark" | "light";

@Injectable({ providedIn: "root" })
export class ThemeService {
  readonly themeMode = signal<ThemeMode>("dark");
  private readonly systemDark = signal<boolean>(true);

  readonly resolvedTheme = computed<ResolvedTheme>(() => {
    const mode = this.themeMode();
    if (mode === "system") {
      return this.systemDark() ? "dark" : "light";
    }
    return mode;
  });

  private mediaQuery?: MediaQueryList;

  constructor() {
    if (typeof window !== "undefined" && typeof window.matchMedia === "function") {
      this.mediaQuery = window.matchMedia("(prefers-color-scheme: dark)");
      this.systemDark.set(this.mediaQuery.matches);
      this.mediaQuery.addEventListener("change", (event) => {
        this.systemDark.set(event.matches);
        if (this.themeMode() === "system") {
          this.applyDomTheme();
        }
      });
    }
    this.applyDomTheme();
    void this.restoreTheme();
  }

  setTheme(mode: ThemeMode): void {
    this.themeMode.set(mode);
    this.applyDomTheme();
    try {
      void invoke("set_window_theme", { theme: mode }).catch(() => undefined);
    } catch {
      // Ignore outside Tauri runtime.
    }
  }

  cycleTheme(): void {
    const current = this.themeMode();
    const next: ThemeMode =
      current === "dark" ? "light" : current === "light" ? "system" : "dark";
    this.setTheme(next);
  }

  private async restoreTheme(): Promise<void> {
    try {
      const saved = await invoke<unknown>("local_storage", {
        function: "get",
        option: "theme",
        value: "",
      });
      if (saved === "light" || saved === "dark" || saved === "system") {
        this.themeMode.set(saved);
        this.applyDomTheme();
        void invoke("set_window_theme", { theme: saved }).catch(() => undefined);
      }
    } catch {
      this.applyDomTheme();
    }
  }

  private applyDomTheme(): void {
    if (typeof document === "undefined") {
      return;
    }
    const resolved = this.resolvedTheme();
    document.documentElement.setAttribute("data-theme", resolved);
    document.documentElement.style.colorScheme = resolved;
  }
}
