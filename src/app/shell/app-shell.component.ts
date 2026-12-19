import { Component, OnInit, inject } from "@angular/core";
import { NavigationEnd, Router, RouterLink, RouterLinkActive, RouterOutlet } from "@angular/router";
import { filter } from "rxjs";
import { TranslatePipe } from "../i18n/translate.pipe";
import { I18nService } from "../i18n/i18n.service";
import { ThemeService } from "../services/theme.service";
import { HardwareStateService } from "../services/hardware-state.service";
import { version } from "../../../package.json";

@Component({
  selector: "app-shell",
  imports: [RouterOutlet, RouterLink, RouterLinkActive, TranslatePipe],
  templateUrl: "./app-shell.component.html",
  styleUrl: "./app-shell.component.scss",
})
export class AppShellComponent implements OnInit {
  readonly hardware = inject(HardwareStateService);
  readonly theme = inject(ThemeService);
  readonly i18n = inject(I18nService);
  private readonly router = inject(Router);

  readonly appVersion = version;
  currentTitleKey = "nav.dashboard";

  readonly navItems = [
    { path: "/", exact: true, icon: "bi-speedometer2", labelKey: "nav.dashboard" },
    { path: "/fan-curves", exact: false, icon: "bi-graph-up", labelKey: "nav.fanCurves" },
    { path: "/power", exact: false, icon: "bi-battery-half", labelKey: "nav.power" },
    { path: "/hardware", exact: false, icon: "bi-sliders", labelKey: "nav.hardware" },
    { path: "/diagnostics", exact: false, icon: "bi-journal-text", labelKey: "nav.diagnostics" },
    { path: "/settings", exact: false, icon: "bi-gear", labelKey: "nav.settings" },
  ];

  ngOnInit(): void {
    this.hardware.init();
    this.syncTitle(this.router.url);
    this.router.events
      .pipe(filter((event): event is NavigationEnd => event instanceof NavigationEnd))
      .subscribe((event) => this.syncTitle(event.urlAfterRedirects));
  }

  private syncTitle(url: string): void {
    const clean = url.split("?")[0];
    const match = this.navItems.find((item) =>
      item.exact ? clean === "/" || clean === "" : clean.startsWith(item.path)
    );
    this.currentTitleKey = match?.labelKey ?? "nav.dashboard";
  }

  getThemeIcon(): string {
    const mode = this.theme.themeMode();
    if (mode === "light") return "bi-sun-fill";
    if (mode === "dark") return "bi-moon-stars-fill";
    return "bi-display";
  }

  getThemeLabelKey(): string {
    const mode = this.theme.themeMode();
    if (mode === "light") return "theme.light";
    if (mode === "dark") return "theme.dark";
    return "theme.system";
  }

  getToastIcon(type: string): string {
    if (type === "success") return "bi-check-circle-fill";
    if (type === "warn") return "bi-exclamation-triangle-fill";
    if (type === "error") return "bi-x-octagon-fill";
    return "bi-info-circle-fill";
  }

  getNavIcon(item: { path: string; icon: string }): string {
    if (item.path === "/power") {
      return this.hardware.batteryState() === "charging" ? "bi-battery-charging" : "bi-battery-half";
    }
    return item.icon;
  }

  getPowerDotClass(): string {
    const state = this.hardware.batteryState();
    const ac = this.hardware.acPresent();
    if (state === "discharging" || ac === false) return "dc";
    if (state === "idle") return "idle";
    if (state === "charging" || state === "full" || ac === true) return "ac";
    return "";
  }

  getPowerStatusLabel(): string {
    const state = this.hardware.batteryState();
    const ac = this.hardware.acPresent();
    if (state === "discharging" && ac === true) {
      return this.i18n.translate("power.stateDischargingAc");
    }
    if (state === "idle" && ac === true) {
      return this.i18n.translate("power.stateIdle");
    }
    if (state === "charging") {
      return this.i18n.translate("power.stateCharging");
    }
    if (state === "full") {
      return this.i18n.translate("power.stateFull");
    }
    if (ac === false) {
      return this.i18n.translate("power.onBattery");
    }
    if (ac === true) {
      return this.i18n.translate("power.acConnected");
    }
    return `v${this.appVersion}`;
  }
}
