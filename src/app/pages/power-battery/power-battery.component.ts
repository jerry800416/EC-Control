import { ChangeDetectorRef, Component, OnDestroy, OnInit, inject } from "@angular/core";
import { FormsModule } from "@angular/forms";
import { invoke } from "@tauri-apps/api/core";
import { TranslatePipe } from "../../i18n/translate.pipe";
import { I18nService } from "../../i18n/i18n.service";
import { HardwareStateService } from "../../services/hardware-state.service";

interface BatteryInfo {
  oem_name: string;
  model: string;
  chemistry: string;
  design_capacity_mah: number | null;
  last_full_mah: number | null;
  remaining_mah: number | null;
  health_percent: number | null;
  cycle_count: number | null;
  present_voltage_mv: number | null;
  present_current_ma: number | null;
  power_watts: number | null;
  ac_present: boolean | null;
  soc_percent: number | null;
  chg_input_current_ma: number | null;
  flags: string;
  battery_state: string;
  charge_mode: string;
  sustainer_state: string;
  sustainer_lower: number | null;
  sustainer_upper: number | null;
  raw_chargecontrol: string;
}

interface UsbPdPortInfo {
  port: number;
  connected: boolean;
  role: string;
  state: string;
  polarity: string;
  pd_rev: string;
  voltage_mv: number | null;
  current_ma: number | null;
  max_voltage_mv: number | null;
  max_current_ma: number | null;
  max_mw: number | null;
  capabilities: string[];
  summary: string;
}

@Component({
  selector: "app-power-battery",
  imports: [FormsModule, TranslatePipe],
  templateUrl: "./power-battery.component.html",
  styleUrl: "./power-battery.component.scss",
})
export class PowerBatteryComponent implements OnInit, OnDestroy {
  readonly hardware = inject(HardwareStateService);
  readonly i18n = inject(I18nService);
  private readonly cdr = inject(ChangeDetectorRef);

  battery: BatteryInfo | null = null;
  ports: UsbPdPortInfo[] = [];
  isLoading = false;
  isApplying = false;
  showAdvanced = false;

  chargeLimitInput: string | number | null = "";
  safeModeSelect: "normal" | "idle" = "normal";
  currentLimitInput: string | number | null = "";
  chargePriority: "off" | "0" | "1" = "off";

  private refreshTimer?: ReturnType<typeof setInterval>;
  private inflightRefresh: Promise<void> | null = null;

  ngOnInit(): void {
    void this.refreshAll(true);
    this.refreshTimer = setInterval(() => {
      if (!this.isApplying) {
        void this.refreshAll(false);
      }
    }, 8000);
  }

  ngOnDestroy(): void {
    if (this.refreshTimer) {
      clearInterval(this.refreshTimer);
    }
  }

  async refreshAll(syncInputs: boolean, force = false): Promise<void> {
    if (this.inflightRefresh) {
      if (!force) {
        return;
      }
      await this.inflightRefresh;
    }
    this.isLoading = true;
    const job = (async () => {
      try {
        const [batt, pd] = await Promise.all([
          invoke<BatteryInfo>("get_battery_info").catch(() => null),
          invoke<UsbPdPortInfo[]>("get_usb_pd_info").catch(() => []),
        ]);
        if (batt) {
          const prev = this.battery;
          const next =
            !force && !batt.raw_chargecontrol && prev?.raw_chargecontrol
              ? {
                  ...batt,
                  charge_mode: prev.charge_mode,
                  sustainer_state: prev.sustainer_state,
                  sustainer_lower: prev.sustainer_lower,
                  sustainer_upper: prev.sustainer_upper,
                  raw_chargecontrol: prev.raw_chargecontrol,
                }
              : batt;
          this.battery = next;
          if (syncInputs) {
            this.chargeLimitInput =
              next.sustainer_state === "on" && next.sustainer_upper !== null
                ? String(next.sustainer_upper)
                : "";
            this.safeModeSelect = next.charge_mode === "idle" ? "idle" : "normal";
          }
        }
        this.ports = pd;
      } finally {
        this.isLoading = false;
        this.inflightRefresh = null;
        this.cdr.detectChanges();
      }
    })();
    this.inflightRefresh = job;
    await job;
  }

  async applyLimitPreset(val: number): Promise<void> {
    this.chargeLimitInput = String(val);
    await this.applyLimit();
  }

  getBatteryStateLabel(): string {
    if (!this.battery) return this.i18n.translate("common.na");
    const st = this.battery.battery_state;
    if (st === "discharging" && this.battery.ac_present === true) {
      return this.i18n.translate("power.stateDischargingAc");
    }
    if (st === "discharging") return this.i18n.translate("power.stateDischarging");
    if (st === "charging") return this.i18n.translate("power.stateCharging");
    if (st === "idle") return this.i18n.translate("power.stateIdle");
    if (st === "full") return this.i18n.translate("power.stateFull");
    return this.i18n.translate("common.na");
  }

  getBatteryStatePillClass(): string {
    const st = this.battery?.battery_state;
    if (st === "charging" || st === "full") return "success";
    if (st === "discharging") return "warning";
    if (st === "idle") return "accent";
    return "";
  }

  getBatteryTitleIcon(): string {
    const st = this.battery?.battery_state;
    if (st === "charging") return "bi-battery-charging";
    if (st === "full") return "bi-battery-full";
    return "bi-battery-half";
  }

  getBatteryStateIcon(): string {
    const st = this.battery?.battery_state;
    if (st === "charging") return "bi-lightning-charge-fill";
    if (st === "discharging") return "bi-arrow-down-circle-fill";
    if (st === "idle") return "bi-pause-circle-fill";
    if (st === "full") return "bi-check-circle-fill";
    return "bi-circle";
  }

  getChargeModeLabel(): string {
    const mode = this.battery?.charge_mode;
    if (mode === "normal") return `${this.i18n.translate("power.ecModeNormal")} (normal)`;
    if (mode === "idle") return `${this.i18n.translate("power.ecModeIdle")} (idle)`;
    if (mode === "discharge") return `${this.i18n.translate("power.ecModeDischarge")} (discharge)`;
    return this.i18n.translate("common.na");
  }

  getSustainerLabel(): string {
    if (!this.battery) return this.i18n.translate("battery.sustainerUnknown");
    if (
      this.battery.sustainer_state === "on" &&
      this.battery.sustainer_lower !== null &&
      this.battery.sustainer_upper !== null
    ) {
      return `${this.i18n.translate("battery.sustainerOn")} ${this.battery.sustainer_lower}% ~ ${this.battery.sustainer_upper}%`;
    }
    if (this.battery.sustainer_state === "off") {
      return this.i18n.translate("battery.sustainerOff");
    }
    return this.i18n.translate("battery.sustainerUnknown");
  }

  getHealthClass(health: number | null): string {
    if (health === null) return "";
    if (health >= 80) return "good";
    if (health >= 65) return "warn";
    return "bad";
  }

  async applyLimit(): Promise<void> {
    const trimmed = String(this.chargeLimitInput ?? "").trim();
    const upper = Number(trimmed);
    if (!/^\d+$/.test(trimmed) || !Number.isInteger(upper) || upper < 5 || upper > 100) {
      this.hardware.notify("warn", this.i18n.translate("battery.invalidLimit"));
      return;
    }
    await this.runBatteryAction("limit", trimmed);
  }

  async disableLimit(): Promise<void> {
    await this.runBatteryAction("disable_limit", "");
  }

  async applySafeMode(): Promise<void> {
    await this.runBatteryAction("mode", this.safeModeSelect);
  }

  async applyDischarge(): Promise<void> {
    await this.runBatteryAction("mode", "discharge");
  }

  async applyCurrentLimit(): Promise<void> {
    const trimmed = String(this.currentLimitInput ?? "").trim();
    const ma = Number(trimmed);
    if (!/^\d+$/.test(trimmed) || !Number.isInteger(ma) || ma <= 0 || ma > 4294967295) {
      this.hardware.notify("warn", this.i18n.translate("battery.invalidCurrent"));
      return;
    }
    await this.runBatteryAction("current", trimmed);
  }

  private async runBatteryAction(
    action: "limit" | "disable_limit" | "mode" | "current",
    value: string
  ): Promise<void> {
    if (this.isApplying) return;
    this.isApplying = true;
    this.cdr.detectChanges();
    try {
      const status = await invoke<string>("battery_control", { action, value });
      if (action === "disable_limit") {
        this.chargeLimitInput = "";
        if (this.battery) {
          this.battery.sustainer_state = "off";
          this.battery.sustainer_lower = null;
          this.battery.sustainer_upper = null;
        }
        this.cdr.detectChanges();
      }
      if (action === "current") {
        this.hardware.notify("success", this.i18n.translate("battery.currentSent"));
      } else {
        this.hardware.notify(
          "success",
          `${this.i18n.translate("battery.ecStatus")} ${status.replace(/\r?\n/g, " · ")}`
        );
      }
      await this.refreshAll(true, true);
      void this.hardware.refreshPowerNow();
    } catch (error) {
      this.hardware.notify("error", `${this.i18n.translate("battery.applyFailed")} ${String(error)}`);
    } finally {
      this.isApplying = false;
      this.cdr.detectChanges();
    }
  }

  async setPriority(port: "off" | "0" | "1"): Promise<void> {
    try {
      await invoke("set_charge_override", { port });
      this.chargePriority = port;
      this.cdr.detectChanges();
      const label =
        port === "off"
          ? this.i18n.translate("power.priorityAuto")
          : `Port ${port}`;
      this.hardware.notify("success", `${this.i18n.translate("power.priorityApplied")} ${label}`);
      await this.refreshAll(false, true);
    } catch (error) {
      this.hardware.notify("error", String(error));
    }
  }

  formatVolts(mv: number | null): string {
    return mv !== null ? `${(mv / 1000).toFixed(2)} V` : this.i18n.translate("common.na");
  }

  formatAmps(ma: number | null): string {
    return ma !== null ? `${(ma / 1000).toFixed(2)} A` : this.i18n.translate("common.na");
  }

  formatWattsFromMvMa(mv: number | null, ma: number | null): string {
    if (mv === null || ma === null) return this.i18n.translate("common.na");
    return `${((mv * ma) / 1_000_000).toFixed(1)} W`;
  }

  formatMaxWatts(mw: number | null): string {
    return mw !== null ? `${(mw / 1000).toFixed(0)} W` : this.i18n.translate("common.na");
  }
}
