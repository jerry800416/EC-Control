import { Injectable, inject, signal } from "@angular/core";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { I18nService } from "../i18n/i18n.service";
import { profile } from "./profiles";

export interface SensorReading {
  name: string;
  temp_c: number;
}

export interface DashboardTelemetry {
  ec_connected: boolean;
  sensors: SensorReading[];
  active_temp: number | null;
  fan_rpm: number | null;
  fan_exists: boolean;
  ac_present: boolean | null;
  battery_soc: number | null;
  battery_state: string;
  charge_mode: string;
  sustainer_upper: number | null;
  battery_power_watts: number | null;
}

export interface ToastItem {
  id: number;
  type: "success" | "info" | "warn" | "error";
  message: string;
}

@Injectable({ providedIn: "root" })
export class HardwareStateService {
  private readonly i18n = inject(I18nService);

  // Telemetry signals (Fan 0 RPM only per user preference)
  readonly boardName = signal<string>("");
  readonly osName = signal<string>("");
  readonly ecConnected = signal<boolean>(true);
  readonly sensors = signal<SensorReading[]>([]);
  readonly activeTemp = signal<number | null>(null);
  readonly fanRpm = signal<number | null>(null);
  readonly fanExists = signal<boolean>(true);
  readonly acPresent = signal<boolean | null>(null);
  readonly batterySoc = signal<number | null>(null);
  readonly batteryState = signal<string>("unknown");
  readonly chargeMode = signal<string>("");
  readonly sustainerUpper = signal<number | null>(null);
  readonly batteryPowerWatts = signal<number | null>(null);

  // Fan control signals
  readonly selectedMode = signal<string>("N/A");
  readonly activeDuty = signal<number | null>(null);
  readonly usingEcAutoFallback = signal<boolean>(false);
  readonly fanBusy = signal<boolean>(false);
  readonly profiles = signal<profile[]>([]);
  readonly hysteresisC = signal<number>(2);

  // Automation & extras signals
  readonly acDcAutoSwitch = signal<boolean>(false);
  readonly acFanProfile = signal<string>("Default");
  readonly dcFanProfile = signal<string>("Quiet");
  readonly kbBacklightSupported = signal<boolean>(false);
  readonly kbBacklightPercent = signal<number>(0);
  readonly kbBacklightRemember = signal<boolean>(false);
  readonly kbBacklightAcDcSync = signal<boolean>(false);
  readonly kbBacklightAc = signal<number>(60);
  readonly kbBacklightDc = signal<number>(20);
  readonly chassisLedNightMode = signal<boolean>(false);

  // Toasts
  readonly toasts = signal<ToastItem[]>([]);
  private nextToastId = 1;

  // Internal runtime state
  private initialized = false;
  private tickTimer?: ReturnType<typeof setInterval>;
  private tickPending = false;
  private tickCount = 0;
  private fanArray: number[] | null = null;
  private customProfileName = "";
  private consecutiveTempMisses = 0;
  private consecutiveFanErrors = 0;
  private readonly maxTempMissesBeforeFallback = 3;
  private readonly maxFanErrorsBeforeFallback = 3;
  private lastAcState: boolean | null = null;
  private lastTooltipSentAt = 0;
  private kbBacklightTimer?: ReturnType<typeof setTimeout>;

  init(): void {
    if (this.initialized) {
      return;
    }
    this.initialized = true;
    void this.bootstrap();
  }

  notify(type: ToastItem["type"], message: string, durationMs = 4000): void {
    const id = this.nextToastId++;
    this.toasts.update((list) => [...list.slice(-4), { id, type, message }]);
    setTimeout(() => this.dismissToast(id), durationMs);
  }

  dismissToast(id: number): void {
    this.toasts.update((list) => list.filter((item) => item.id !== id));
  }

  getProfileDisplayName(name: string): string {
    const map: Record<string, string> = {
      Auto: "home.auto",
      Off: "home.off",
      Max: "home.max",
      Default: "fan.defaultProfile",
      Aggressive: "fan.aggressiveProfile",
      Quiet: "fan.quietProfile",
      "N/A": "common.na",
    };
    const key = map[name];
    return key ? this.i18n.translate(key) : name;
  }

  private logEvent(level: "INFO" | "WARN" | "ERROR", category: string, message: string): void {
    void invoke("log_event", { level, category, message }).catch(() => {});
  }

  private async getStorage(key: string): Promise<string> {
    try {
      const value = await invoke<unknown>("local_storage", {
        function: "get",
        option: key,
        value: "",
      });
      return typeof value === "string" ? value : "";
    } catch {
      return "";
    }
  }

  private async saveStorage(key: string, value: string): Promise<void> {
    try {
      await invoke("local_storage", {
        function: "save",
        option: key,
        value,
      });
    } catch {
      // Ignore storage errors silently in UI loop.
    }
  }

  private isValidCurve(array: unknown): array is number[] {
    return (
      Array.isArray(array) &&
      array.length === 13 &&
      array.every(
        (value) => typeof value === "number" && Number.isInteger(value) && value >= 0 && value <= 100
      )
    );
  }

  private async bootstrap(): Promise<void> {
    try {
      const [os, board] = await Promise.all([
        invoke<string>("os").catch(() => "unknown"),
        invoke<string>("boardname").catch(() => "Unknown"),
      ]);
      this.osName.set(os);
      this.boardName.set(board);

      if (os !== "linux") {
        const savedZoom = await this.getStorage("zoom");
        const parsedZoom = Number(savedZoom);
        if (savedZoom && Number.isFinite(parsedZoom) && parsedZoom >= 50 && parsedZoom <= 200) {
          void invoke("setzoom", { scale: parsedZoom / 100 }).catch(() => {});
        }
      }

      const [
        fanBoot,
        hysRaw,
        acDcSwitch,
        acProf,
        dcProf,
        kbRem,
        kbSaved,
        kbSync,
        kbAc,
        kbDc,
        nightMode,
      ] = await Promise.all([
        this.getStorage("fan_boot"),
        this.getStorage("fan_hysteresis_c"),
        this.getStorage("ac_dc_auto_switch"),
        this.getStorage("ac_fan_profile"),
        this.getStorage("dc_fan_profile"),
        this.getStorage("kb_backlight_remember"),
        this.getStorage("kb_backlight_saved"),
        this.getStorage("kb_backlight_ac_dc_sync"),
        this.getStorage("kb_backlight_ac"),
        this.getStorage("kb_backlight_dc"),
        this.getStorage("chassis_led_night_mode"),
      ]);

      const hys = Number(hysRaw);
      if (hysRaw !== "" && Number.isInteger(hys) && hys >= 0 && hys <= 5) {
        this.hysteresisC.set(hys);
      }
      this.acDcAutoSwitch.set(acDcSwitch === "true");
      if (acProf) this.acFanProfile.set(acProf);
      if (dcProf) this.dcFanProfile.set(dcProf);
      this.kbBacklightRemember.set(kbRem === "true");
      this.kbBacklightAcDcSync.set(kbSync === "true");
      if (kbAc !== "" && Number.isFinite(Number(kbAc))) {
        this.kbBacklightAc.set(Math.min(100, Math.max(0, Math.round(Number(kbAc)))));
      }
      if (kbDc !== "" && Number.isFinite(Number(kbDc))) {
        this.kbBacklightDc.set(Math.min(100, Math.max(0, Math.round(Number(kbDc)))));
      }
      this.chassisLedNightMode.set(nightMode === "true");

      await this.reloadProfiles();

      // Fetch initial telemetry including AC/battery power state
      await this.runTick(true);

      // Query keyboard backlight & optionally restore saved brightness
      const kbInfo = await invoke<{ supported: boolean; percent: number }>("get_kb_backlight").catch(
        () => ({ supported: false, percent: 0 })
      );
      this.kbBacklightSupported.set(kbInfo.supported);
      this.kbBacklightPercent.set(kbInfo.percent);
      if (kbInfo.supported) {
        const ac = this.acPresent();
        if (this.kbBacklightAcDcSync() && ac !== null) {
          await this.setKbBacklight(ac ? this.kbBacklightAc() : this.kbBacklightDc(), false);
        } else if (this.kbBacklightRemember() && kbSaved !== "") {
          const val = Number(kbSaved);
          if (Number.isFinite(val) && val >= 0 && val <= 100) {
            await this.setKbBacklight(Math.round(val), false);
          }
        }
      }

      // Restore Night Mode chassis LEDs if previously enabled
      if (this.chassisLedNightMode()) {
        await invoke("set_all_chassis_leds", { mode: "off" }).catch(() => {});
      }

      // Apply initial fan mode according to AC/DC rule or fan_boot
      if (this.fanExists()) {
        if (this.acDcAutoSwitch() && this.acPresent() !== null) {
          const target = this.acPresent() ? this.acFanProfile() : this.dcFanProfile();
          await this.applyModeOrProfile(target, true);
        } else if (fanBoot === "true") {
          const selected = this.profiles().find((p) => p.selected);
          if (selected && this.isValidCurve(selected.array)) {
            await this.applyCustomProfile(selected.name, selected.array, true);
          } else {
            await this.setFanMode("auto", true);
          }
        } else {
          await this.setFanMode("auto", true);
        }
      }

      this.registerTauriListeners();
      this.startPolling();
    } catch (error) {
      this.logEvent("ERROR", "app", `Startup bootstrap failed: ${String(error)}`);
    }
  }

  private registerTauriListeners(): void {
    void listen<{ name: string; array: number[]; temp: number; duty?: number }>("fan_curve", (event) => {
      const { name, array, temp, duty } = event.payload;
      if (!this.isValidCurve(array)) {
        return;
      }
      this.fanArray = [...array];
      this.activeTemp.set(temp);
      if (typeof duty === "number") {
        this.activeDuty.set(duty);
      }
      this.customProfileName = name;
      this.selectedMode.set(name);
      this.usingEcAutoFallback.set(false);
      this.consecutiveTempMisses = 0;
      this.consecutiveFanErrors = 0;
      void this.reloadProfiles();
      this.updateTrayTooltipNow();
    }).catch(() => {});

    void listen<string>("tray-fan-action", (event) => {
      const action = event.payload;
      if (typeof action === "string") {
        void this.applyModeOrProfile(action.replace(/^profile:/, ""));
      }
    }).catch(() => {});
  }

  private startPolling(): void {
    if (this.tickTimer) {
      clearInterval(this.tickTimer);
    }
    this.tickTimer = setInterval(() => {
      this.tickCount += 1;
      void this.runTick(this.tickCount % 3 === 0);
    }, 2000);
  }

  private isTransientEcError(error: unknown): boolean {
    const lower = String(error ?? "").toLowerCase();
    return (
      lower.includes("errno 4d5") ||
      lower.includes("0x4d5") ||
      lower.includes("error_retry") ||
      lower.includes("ec result 255") ||
      lower.includes("ec_res_busy") ||
      lower.includes("ec_res_in_progress") ||
      lower.includes("ec_res_timeout") ||
      lower.includes("timed out") ||
      lower.includes("timeout")
    );
  }

  private async runTick(includePower: boolean): Promise<void> {
    if (this.tickPending) {
      return;
    }
    this.tickPending = true;
    try {
      const telemetry = await invoke<DashboardTelemetry>("get_dashboard_telemetry", {
        includePower,
      });
      this.ecConnected.set(telemetry.ec_connected);
      this.sensors.set(telemetry.sensors);
      this.activeTemp.set(telemetry.active_temp);
      this.fanExists.set(telemetry.fan_exists || telemetry.fan_rpm !== null);
      this.fanRpm.set(telemetry.fan_rpm);

      if (includePower) {
        if (telemetry.battery_state) {
          this.batteryState.set(telemetry.battery_state);
        }
        this.chargeMode.set(telemetry.charge_mode ?? "");
        this.sustainerUpper.set(telemetry.sustainer_upper ?? null);
        this.batteryPowerWatts.set(telemetry.battery_power_watts ?? null);
      }

      if (includePower && telemetry.ac_present !== null) {
        const prevAc = this.lastAcState;
        this.lastAcState = telemetry.ac_present;
        this.acPresent.set(telemetry.ac_present);
        if (telemetry.battery_soc !== null) {
          this.batterySoc.set(telemetry.battery_soc);
        }
        if (prevAc !== null && prevAc !== telemetry.ac_present) {
          await this.handleAcDcTransition(telemetry.ac_present);
        }
      } else if (telemetry.battery_soc !== null) {
        this.batterySoc.set(telemetry.battery_soc);
      }

      if (this.customProfileName && this.fanArray && !this.fanBusy()) {
        await this.tickCustomFan(telemetry.active_temp);
      }

      const now = Date.now();
      if (now - this.lastTooltipSentAt >= 3000) {
        this.updateTrayTooltipNow();
      }
    } catch {
      this.ecConnected.set(false);
    } finally {
      this.tickPending = false;
    }
  }

  private async handleAcDcTransition(isAc: boolean): Promise<void> {
    const label = isAc ? "AC" : "DC";
    this.logEvent("INFO", "power", `Power source changed to ${label}`);

    if (this.acDcAutoSwitch()) {
      const target = isAc ? this.acFanProfile() : this.dcFanProfile();
      this.logEvent("INFO", "fan", `AC/DC auto-switching fan to "${target}"`);
      const ok = await this.applyModeOrProfile(target, true);
      if (ok) {
        this.notify(
          "info",
          `${this.i18n.translate(isAc ? "power.acConnected" : "power.onBattery")} → ${this.getProfileDisplayName(target)}`
        );
      }
    }

    if (this.kbBacklightAcDcSync() && this.kbBacklightSupported()) {
      const brightness = isAc ? this.kbBacklightAc() : this.kbBacklightDc();
      await this.setKbBacklight(brightness, false);
    }
  }

  private async tickCustomFan(temp: number | null): Promise<void> {
    if (!this.fanArray) {
      return;
    }
    try {
      if (temp === null) {
        this.consecutiveTempMisses += 1;
        if (this.consecutiveTempMisses < this.maxTempMissesBeforeFallback) {
          if (this.consecutiveTempMisses === 1) {
            this.logEvent(
              "WARN",
              "fan",
              `Temperature reading unavailable (1/${this.maxTempMissesBeforeFallback}); holding custom fan curve`
            );
          }
          return;
        }
        if (!this.usingEcAutoFallback()) {
          this.logEvent(
            "WARN",
            "fan",
            `Temperature unavailable for ${this.consecutiveTempMisses} consecutive ticks; temporarily switching to EC Auto`
          );
          try {
            await invoke("set_fan_mode", { mode: "auto" });
            this.usingEcAutoFallback.set(true);
            this.selectedMode.set("Auto");
            this.activeDuty.set(null);
            this.consecutiveFanErrors = 0;
            this.updateTrayTooltipNow();
          } catch (fallbackError) {
            this.logEvent(
              "WARN",
              "fan",
              `Temporary fallback to EC Auto failed; keeping custom curve armed: ${String(fallbackError)}`
            );
          }
        }
        return;
      }

      this.consecutiveTempMisses = 0;
      const duty = await invoke<number>("set_custom_fan", {
        temp,
        array: this.fanArray,
        force: this.usingEcAutoFallback(),
      });
      this.activeDuty.set(duty);

      if (this.consecutiveFanErrors > 0) {
        this.logEvent(
          "INFO",
          "fan",
          `Custom fan recovered after ${this.consecutiveFanErrors} failed tick(s) (profile=${this.customProfileName}, temp=${temp}C)`
        );
        this.consecutiveFanErrors = 0;
      }
      if (this.usingEcAutoFallback()) {
        this.usingEcAutoFallback.set(false);
        this.selectedMode.set(this.customProfileName);
        this.logEvent(
          "INFO",
          "fan",
          `Temperature recovered (${temp}C); resumed custom fan profile "${this.customProfileName}"`
        );
        this.updateTrayTooltipNow();
      }
    } catch (error) {
      this.consecutiveFanErrors += 1;
      if (this.consecutiveFanErrors < this.maxFanErrorsBeforeFallback) {
        this.logEvent(
          "WARN",
          "fan",
          `Custom fan tick failed (${this.consecutiveFanErrors}/${this.maxFanErrorsBeforeFallback}); keeping custom curve: ${String(error)}`
        );
        return;
      }
      if (this.isTransientEcError(error)) {
        if (!this.usingEcAutoFallback()) {
          this.logEvent(
            "WARN",
            "fan",
            `Custom fan "${this.customProfileName}" hit ${this.consecutiveFanErrors} transient EC busy errors; temporarily switching to EC Auto until EC responds`
          );
          try {
            await invoke("set_fan_mode", { mode: "auto" });
            this.usingEcAutoFallback.set(true);
            this.selectedMode.set("Auto");
            this.activeDuty.set(null);
            this.updateTrayTooltipNow();
          } catch (fallbackError) {
            this.logEvent(
              "WARN",
              "fan",
              `Temporary fallback to EC Auto failed; keeping custom curve armed: ${String(fallbackError)}`
            );
          }
        }
        this.consecutiveFanErrors = 0;
        return;
      }
      this.consecutiveFanErrors = 0;
      const failedProfile = this.customProfileName;
      this.customProfileName = "";
      this.fanArray = null;
      this.logEvent(
        "ERROR",
        "fan",
        `Custom fan "${failedProfile}" failed ${this.maxFanErrorsBeforeFallback} consecutive ticks; falling back to EC Auto: ${String(error)}`
      );
      this.notify("error", `${this.i18n.translate("home.fanCommandFailed")} ${String(error)}`);
      try {
        await invoke("set_fan_mode", { mode: "auto" });
        this.usingEcAutoFallback.set(false);
        this.selectedMode.set("Auto");
        this.activeDuty.set(null);
        this.updateTrayTooltipNow();
      } catch (fallbackError) {
        this.logEvent("ERROR", "fan", `Fallback to EC Auto also failed: ${String(fallbackError)}`);
        this.selectedMode.set("N/A");
      }
    }
  }

  private updateTrayTooltipNow(): void {
    this.lastTooltipSentAt = Date.now();
    const temp = this.activeTemp();
    const modeLabel = this.getProfileDisplayName(this.selectedMode());
    const duty = this.activeDuty();
    const tempPart = temp !== null ? `${temp}°C` : this.i18n.translate("common.na");
    const dutyPart = duty !== null ? ` ${duty}%` : "";
    const tooltip = `${this.i18n.translate("app.name")} — ${tempPart} | ${modeLabel}${dutyPart}`;
    void invoke("update_tray_tooltip", { tooltip }).catch(() => {});
  }

  async reloadProfiles(): Promise<profile[]> {
    const raw = await invoke<string>("get_fan_json");
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) {
      throw new Error("Invalid fan profiles");
    }
    this.profiles.set(parsed);
    return parsed;
  }

  async persistProfiles(updated: profile[]): Promise<void> {
    await this.saveStorage("profiles", JSON.stringify(updated));
    this.profiles.set(updated);
  }

  async addProfile(name: string): Promise<boolean> {
    const clean = name.trim();
    if (!clean) {
      return false;
    }
    const existing = this.profiles();
    if (existing.some((p) => p.name.toLowerCase() === clean.toLowerCase())) {
      this.notify("warn", this.i18n.translate("fan.profileExists"));
      return false;
    }
    const nextId = existing.length > 0 ? Math.max(...existing.map((p) => p.id)) + 1 : 0;
    const item: profile = {
      id: nextId,
      name: clean,
      array: [0, 10, 25, 40, 60, 80, 95, 100, 100, 100, 100, 100, 100],
      selected: false,
      disabled: true,
      class: "transparent",
      img_class: "btn-outline-info",
      img: "\uF4CB",
    };
    await this.persistProfiles([...existing, item]);
    this.notify("success", this.i18n.translate("fan.profileSaved"));
    return true;
  }

  async renameProfile(index: number, newName: string): Promise<boolean> {
    const clean = newName.trim();
    const list = [...this.profiles()];
    if (!clean || index < 0 || index >= list.length) {
      return false;
    }
    const oldName = list[index].name;
    if (list.some((p, i) => i !== index && p.name.toLowerCase() === clean.toLowerCase())) {
      this.notify("warn", this.i18n.translate("fan.profileExists"));
      return false;
    }
    list[index] = { ...list[index], name: clean };
    await this.persistProfiles(list);
    if (this.customProfileName === oldName) {
      this.customProfileName = clean;
      this.selectedMode.set(clean);
    }
    if (this.acFanProfile() === oldName) {
      this.acFanProfile.set(clean);
      await this.saveStorage("ac_fan_profile", clean);
    }
    if (this.dcFanProfile() === oldName) {
      this.dcFanProfile.set(clean);
      await this.saveStorage("dc_fan_profile", clean);
    }
    return true;
  }

  async deleteProfile(index: number): Promise<boolean> {
    const list = [...this.profiles()];
    if (index < 0 || index >= list.length || list.length <= 1) {
      return false;
    }
    const removed = list[index];
    list.splice(index, 1);
    if (removed.selected && list.length > 0) {
      list[0] = { ...list[0], selected: true };
    }
    await this.persistProfiles(list);
    if (this.customProfileName === removed.name) {
      await this.setFanMode("auto", true);
    }
    return true;
  }

  async applyModeOrProfile(target: string, silent = false): Promise<boolean> {
    const lower = target.toLowerCase();
    if (lower === "auto" || lower === "off" || lower === "max") {
      return this.setFanMode(lower as "auto" | "off" | "max", silent);
    }
    const found = this.profiles().find((p) => p.name === target);
    if (found) {
      return this.applyCustomProfile(found.name, found.array, silent);
    }
    return this.setFanMode("auto", silent);
  }

  async setFanMode(mode: "auto" | "off" | "max", silent = false): Promise<boolean> {
    if (this.fanBusy()) {
      return false;
    }
    this.fanBusy.set(true);
    try {
      await invoke("set_fan_mode", { mode });
      this.customProfileName = "";
      this.fanArray = null;
      this.usingEcAutoFallback.set(false);
      this.consecutiveTempMisses = 0;
      this.consecutiveFanErrors = 0;
      this.selectedMode.set(mode === "auto" ? "Auto" : mode === "off" ? "Off" : "Max");
      this.activeDuty.set(mode === "off" ? 0 : mode === "max" ? 100 : null);
      this.updateTrayTooltipNow();
      if (!silent) {
        this.notify(
          "success",
          `${this.i18n.translate("home.mode")}: ${this.getProfileDisplayName(this.selectedMode())}`
        );
      }
      return true;
    } catch (error) {
      this.logEvent("ERROR", "fan", `Failed to set fan mode ${mode}: ${String(error)}`);
      this.notify("error", `${this.i18n.translate("home.fanCommandFailed")} ${String(error)}`);
      return false;
    } finally {
      this.fanBusy.set(false);
    }
  }

  async applyCustomProfile(
    profileName: string,
    curveArray?: number[],
    silent = false
  ): Promise<boolean> {
    if (this.fanBusy()) {
      return false;
    }
    const targetProfile = this.profiles().find((p) => p.name === profileName);
    const array = curveArray ?? targetProfile?.array;
    if (!this.isValidCurve(array)) {
      this.notify("error", this.i18n.translate("fan.invalidCurve"));
      return false;
    }
    this.fanBusy.set(true);
    try {
      const temp = this.activeTemp();
      if (temp === null) {
        this.fanArray = [...array];
        this.customProfileName = profileName;
        this.usingEcAutoFallback.set(true);
        try {
          await invoke("set_fan_mode", { mode: "auto" });
          this.selectedMode.set("Auto");
          this.activeDuty.set(null);
        } catch (fallbackError) {
          this.logEvent(
            "WARN",
            "fan",
            `Temporary fallback to EC Auto failed while arming "${profileName}": ${String(fallbackError)}`
          );
        }
        this.notify("warn", this.i18n.translate("settings.fanTempSensorUnavailableHint"));
        return false;
      }
      const duty = await invoke<number>("set_custom_fan", {
        temp,
        array: [...array],
        force: true,
      });
      this.fanArray = [...array];
      this.customProfileName = profileName;
      this.selectedMode.set(profileName);
      this.activeDuty.set(duty);
      this.usingEcAutoFallback.set(false);
      this.consecutiveTempMisses = 0;
      this.consecutiveFanErrors = 0;

      const updated = this.profiles().map((p) => ({ ...p, selected: p.name === profileName }));
      await this.persistProfiles(updated);
      this.updateTrayTooltipNow();
      if (!silent) {
        this.notify(
          "success",
          `${this.getProfileDisplayName(profileName)} (${duty}%)`
        );
      }
      return true;
    } catch (error) {
      this.logEvent("ERROR", "fan", `Failed to apply profile "${profileName}": ${String(error)}`);
      this.notify("error", `${this.i18n.translate("home.fanCommandFailed")} ${String(error)}`);
      return false;
    } finally {
      this.fanBusy.set(false);
    }
  }

  async saveCurveOnly(profileName: string, array: number[]): Promise<boolean> {
    if (!this.isValidCurve(array)) {
      this.notify("error", this.i18n.translate("fan.invalidCurve"));
      return false;
    }
    const updated = this.profiles().map((p) =>
      p.name === profileName ? { ...p, array: [...array] } : p
    );
    await this.persistProfiles(updated);
    if (this.customProfileName === profileName) {
      this.fanArray = [...array];
    }
    this.notify("success", this.i18n.translate("fan.profileSaved"));
    return true;
  }

  async refreshPowerNow(): Promise<void> {
    let waited = 0;
    while (this.tickPending && waited < 4000) {
      await new Promise((resolve) => setTimeout(resolve, 100));
      waited += 100;
    }
    await this.runTick(true);
  }

  async saveAndApplyProfile(profileName: string, array: number[]): Promise<boolean> {
    if (!this.isValidCurve(array)) {
      this.notify("error", this.i18n.translate("fan.invalidCurve"));
      return false;
    }
    try {
      const duty = await invoke<number>("transfer_fan_curves", {
        name: profileName,
        array: [...array],
      });
      await this.reloadProfiles();
      this.fanArray = [...array];
      this.customProfileName = profileName;
      this.selectedMode.set(profileName);
      if (typeof duty === "number") {
        this.activeDuty.set(duty);
      }
      this.usingEcAutoFallback.set(false);
      this.consecutiveTempMisses = 0;
      this.consecutiveFanErrors = 0;
      this.updateTrayTooltipNow();
      this.notify("success", `${this.getProfileDisplayName(profileName)} — ${this.i18n.translate("common.applied")}`);
      return true;
    } catch (error) {
      this.notify("error", `${this.i18n.translate("home.fanCommandFailed")} ${String(error)}`);
      return false;
    }
  }

  async setHysteresis(value: number): Promise<void> {
    const clamped = Math.max(0, Math.min(5, Math.round(value)));
    this.hysteresisC.set(clamped);
    await this.saveStorage("fan_hysteresis_c", String(clamped));
  }

  async setAcDcAutoSwitch(enabled: boolean): Promise<void> {
    this.acDcAutoSwitch.set(enabled);
    await this.saveStorage("ac_dc_auto_switch", String(enabled));
    if (enabled && this.acPresent() !== null) {
      const target = this.acPresent() ? this.acFanProfile() : this.dcFanProfile();
      await this.applyModeOrProfile(target);
    }
  }

  async setAcFanProfile(name: string): Promise<void> {
    this.acFanProfile.set(name);
    await this.saveStorage("ac_fan_profile", name);
  }

  async setDcFanProfile(name: string): Promise<void> {
    this.dcFanProfile.set(name);
    await this.saveStorage("dc_fan_profile", name);
  }

  setKbBacklightDebounced(percent: number): void {
    const clamped = Math.max(0, Math.min(100, Math.round(percent)));
    this.kbBacklightPercent.set(clamped);
    if (this.kbBacklightTimer) {
      clearTimeout(this.kbBacklightTimer);
    }
    this.kbBacklightTimer = setTimeout(() => {
      void this.setKbBacklight(clamped, true);
    }, 80);
  }

  async setKbBacklight(percent: number, persist = true): Promise<boolean> {
    const clamped = Math.max(0, Math.min(100, Math.round(percent)));
    try {
      await invoke<number>("set_kb_backlight", { percent: clamped });
      this.kbBacklightPercent.set(clamped);
      if (persist && this.kbBacklightRemember()) {
        await this.saveStorage("kb_backlight_saved", String(clamped));
      }
      return true;
    } catch (error) {
      this.notify("error", String(error));
      return false;
    }
  }

  async setKbBacklightRemember(enabled: boolean): Promise<void> {
    this.kbBacklightRemember.set(enabled);
    await this.saveStorage("kb_backlight_remember", String(enabled));
    if (enabled) {
      await this.saveStorage("kb_backlight_saved", String(this.kbBacklightPercent()));
    }
  }

  async setKbBacklightAcDcSync(enabled: boolean): Promise<void> {
    this.kbBacklightAcDcSync.set(enabled);
    await this.saveStorage("kb_backlight_ac_dc_sync", String(enabled));
    if (enabled && this.kbBacklightSupported() && this.acPresent() !== null) {
      await this.setKbBacklight(
        this.acPresent() ? this.kbBacklightAc() : this.kbBacklightDc(),
        false
      );
    }
  }

  async setKbBacklightAc(percent: number): Promise<void> {
    const clamped = Math.max(0, Math.min(100, Math.round(percent)));
    this.kbBacklightAc.set(clamped);
    await this.saveStorage("kb_backlight_ac", String(clamped));
  }

  async setKbBacklightDc(percent: number): Promise<void> {
    const clamped = Math.max(0, Math.min(100, Math.round(percent)));
    this.kbBacklightDc.set(clamped);
    await this.saveStorage("kb_backlight_dc", String(clamped));
  }

  async setChassisNightMode(enabled: boolean): Promise<boolean> {
    try {
      await invoke("set_all_chassis_leds", { mode: enabled ? "off" : "auto" });
      this.chassisLedNightMode.set(enabled);
      this.notify(
        "success",
        this.i18n.translate(enabled ? "hardware.nightModeOn" : "hardware.nightModeOff")
      );
      return true;
    } catch (error) {
      this.notify("error", String(error));
      return false;
    }
  }
}
