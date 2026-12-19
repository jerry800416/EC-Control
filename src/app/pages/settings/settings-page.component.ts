import { ChangeDetectorRef, Component, OnInit, inject } from "@angular/core";
import { FormsModule } from "@angular/forms";
import { invoke } from "@tauri-apps/api/core";
import { version } from "../../../../package.json";
import { I18nService } from "../../i18n/i18n.service";
import { TranslatePipe } from "../../i18n/translate.pipe";
import { ThemeService } from "../../services/theme.service";
import { HardwareStateService } from "../../services/hardware-state.service";

@Component({
  selector: "app-settings-page",
  imports: [FormsModule, TranslatePipe],
  templateUrl: "./settings-page.component.html",
  styleUrl: "./settings-page.component.scss",
})
export class SettingsPageComponent implements OnInit {
  readonly i18n = inject(I18nService);
  readonly theme = inject(ThemeService);
  readonly hardware = inject(HardwareStateService);
  private readonly cdr = inject(ChangeDetectorRef);

  readonly appVersion = version;
  isLinux = false;
  zoom = "100";

  fanBoot = false;
  trayOnExit = false;
  startInTray = false;
  startOnBoot = false;

  sensors: string[] = [];
  sensorStates: boolean[] = [];
  selectedFanSensor = "";
  sensorsLoaded = false;
  isSensorUnavailable = false;

  readonly zoomOptions = ["75", "85", "90", "100", "110", "125", "150"];

  async ngOnInit(): Promise<void> {
    const [os, fanBoot, appTray, startTray, appBoot, savedZoom, savedFanSensor, sensorData] =
      await Promise.all([
        invoke<string>("os").catch(() => "windows"),
        this.getStorage("fan_boot"),
        this.getStorage("app_tray"),
        this.getStorage("start_app_tray"),
        this.getStorage("app_boot"),
        this.getStorage("zoom"),
        this.getStorage("fan_temp_sensor"),
        invoke<string>("get_sensors").catch(() => ""),
      ]);

    this.isLinux = os === "linux";
    this.fanBoot = fanBoot === "true";
    this.trayOnExit = appTray === "true";
    this.startInTray = startTray === "true";
    this.startOnBoot = appBoot === "true";
    this.zoom = savedZoom || "100";
    this.selectedFanSensor = savedFanSensor;

    this.sensors = sensorData
      .split(/\r?\n/)
      .map((s) => s.trim())
      .filter((s) => s.length > 0);
    this.sensorsLoaded = true;

    const savedSelection = await this.getStorage("sensor_selection");
    if (savedSelection.trim() !== "") {
      const states = savedSelection.trim().split(" ");
      this.sensorStates = this.sensors.map((_, idx) =>
        states[idx] !== undefined ? states[idx] === "true" : true
      );
    } else {
      this.sensorStates = this.sensors.map(() => true);
    }

    this.checkSensorAvailability();
    this.cdr.detectChanges();
  }

  private async getStorage(key: string): Promise<string> {
    try {
      const v = await invoke<unknown>("local_storage", {
        function: "get",
        option: key,
        value: "",
      });
      return typeof v === "string" ? v : "";
    } catch {
      return "";
    }
  }

  private saveStorage(key: string, value: string): void {
    void invoke("local_storage", { function: "save", option: key, value }).catch(() => {});
  }

  toggleOption(key: "fan_boot" | "app_tray" | "start_app_tray" | "app_boot", checked: boolean): void {
    if (key === "fan_boot") this.fanBoot = checked;
    if (key === "app_tray") this.trayOnExit = checked;
    if (key === "start_app_tray") this.startInTray = checked;
    if (key === "app_boot") {
      this.startOnBoot = checked;
      void invoke("autostart", { value: checked }).catch((error) => {
        this.hardware.notify("error", String(error));
      });
    }
    this.saveStorage(key, String(checked));
  }

  updateZoom(value: string): void {
    this.zoom = value;
    const scale = Number(value) / 100;
    if (Number.isFinite(scale) && scale > 0) {
      void invoke("setzoom", { scale }).catch(() => {});
    }
    this.saveStorage("zoom", value);
  }

  changeLanguage(lang: string): void {
    this.i18n.setLanguage(lang);
  }

  checkSensorAvailability(): void {
    if (!this.selectedFanSensor) {
      this.isSensorUnavailable = false;
      return;
    }
    if (this.sensorsLoaded) {
      this.isSensorUnavailable = !this.sensors.includes(this.selectedFanSensor);
    }
  }

  updateFanTempSensor(sensorName: string): void {
    this.selectedFanSensor = sensorName;
    this.checkSensorAvailability();
    this.saveStorage("fan_temp_sensor", sensorName);
  }

  changeSensor(index: number, checked: boolean): void {
    this.sensorStates[index] = checked;
    this.saveStorage("sensor_selection", this.sensorStates.join(" ") + " ");
  }

  getFanTargets(): string[] {
    const builtIn = ["Auto", "Off", "Max"];
    const custom = this.hardware.profiles().map((p) => p.name);
    return [...builtIn, ...custom];
  }

  confirmReset(): void {
    if (confirm(this.i18n.translate("settings.resetConfirm"))) {
      void invoke("reset");
    }
  }
}
