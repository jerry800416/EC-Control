import { Component, inject } from "@angular/core";
import { RouterLink } from "@angular/router";
import { TranslatePipe } from "../../i18n/translate.pipe";
import { HardwareStateService } from "../../services/hardware-state.service";

@Component({
  selector: "app-dashboard",
  imports: [TranslatePipe, RouterLink],
  templateUrl: "./dashboard.component.html",
  styleUrl: "./dashboard.component.scss",
})
export class DashboardComponent {
  readonly hardware = inject(HardwareStateService);

  getTempPercent(tempC: number): number {
    return Math.max(0, Math.min(100, Math.round(((tempC - 25) / 70) * 100)));
  }

  getTempLevel(tempC: number): "cool" | "warm" | "hot" {
    if (tempC >= 70) return "hot";
    if (tempC >= 50) return "warm";
    return "cool";
  }

  isBuiltInMode(mode: string): boolean {
    return mode === "Auto" || mode === "Off" || mode === "Max";
  }

  isCustomModeActive(): boolean {
    const mode = this.hardware.selectedMode();
    return mode !== "N/A" && !this.isBuiltInMode(mode);
  }

  async clickCustom(): Promise<void> {
    const list = this.hardware.profiles();
    const target = list.find((p) => p.selected) ?? list[0];
    if (target) {
      await this.hardware.applyCustomProfile(target.name, target.array);
    }
  }
}
