import { Component, inject } from "@angular/core";
import { RouterLink } from "@angular/router";
import { TranslatePipe } from "../../i18n/translate.pipe";
import { I18nService } from "../../i18n/i18n.service";
import { HardwareStateService } from "../../services/hardware-state.service";

@Component({
  selector: "app-dashboard",
  imports: [TranslatePipe, RouterLink],
  templateUrl: "./dashboard.component.html",
  styleUrl: "./dashboard.component.scss",
})
export class DashboardComponent {
  readonly hardware = inject(HardwareStateService);
  private readonly i18n = inject(I18nService);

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

  getPowerIcon(): string {
    const state = this.hardware.batteryState();
    if (state === "charging") return "bi-battery-charging";
    if (state === "discharging") return "bi-battery-half";
    if (state === "idle") return "bi-pause-circle";
    if (state === "full") return "bi-battery-full";
    if (this.hardware.acPresent() === true) return "bi-plug-fill";
    return "bi-battery-half";
  }

  getPowerFootText(): string {
    const state = this.hardware.batteryState();
    const ac = this.hardware.acPresent();
    const limit = this.hardware.sustainerUpper();
    const watts = this.hardware.batteryPowerWatts();

    let label = this.i18n.translate("common.na");
    if (state === "discharging" && ac === true) {
      label = this.i18n.translate("power.stateDischargingAc");
    } else if (state === "idle" && ac === true) {
      label = this.i18n.translate("power.stateIdle");
    } else if (state === "charging") {
      label = this.i18n.translate("power.stateCharging");
    } else if (state === "full") {
      label = this.i18n.translate("power.stateFull");
    } else if (ac === false) {
      label = this.i18n.translate("power.onBattery");
    } else if (ac === true) {
      label = this.i18n.translate("power.acConnected");
    }

    const parts = [label];
    if (watts !== null && Math.abs(watts) >= 0.5) {
      parts.push(`${watts > 0 ? "+" : ""}${watts.toFixed(1)} W`);
    }
    if (limit !== null) {
      parts.push(this.i18n.translate("power.limitShort", { val: limit }));
    }
    return parts.join(" · ");
  }
}
