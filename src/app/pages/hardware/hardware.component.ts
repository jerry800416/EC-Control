import { ChangeDetectorRef, Component, OnInit, inject } from "@angular/core";
import { FormsModule } from "@angular/forms";
import { invoke } from "@tauri-apps/api/core";
import { TranslatePipe } from "../../i18n/translate.pipe";
import { I18nService } from "../../i18n/i18n.service";
import { HardwareStateService } from "../../services/hardware-state.service";

interface ChassisLedInfo {
  name: string;
  supported: boolean;
  colors: string[];
}

interface StylusChargerInfo {
  supported: boolean;
  state: string;
  battery_percent: number | null;
  fw_version: string;
  errors: string;
}

interface SwitchesInfo {
  supported: boolean;
  lid_open: boolean | null;
  tablet_mode: boolean | null;
  tablet_angle: number | null;
  tablet_hysteresis: number | null;
}

interface HardwareExtras {
  kb_backlight: { supported: boolean; percent: number };
  leds: ChassisLedInfo[];
  stylus_charger: StylusChargerInfo;
  switches: SwitchesInfo;
}

@Component({
  selector: "app-hardware",
  imports: [FormsModule, TranslatePipe],
  templateUrl: "./hardware.component.html",
  styleUrl: "./hardware.component.scss",
})
export class HardwareComponent implements OnInit {
  readonly hardware = inject(HardwareStateService);
  readonly i18n = inject(I18nService);
  private readonly cdr = inject(ChangeDetectorRef);

  extras: HardwareExtras | null = null;
  isLoading = false;
  angleInput = 180;
  hysInput = 20;

  ngOnInit(): void {
    void this.refreshExtras();
  }

  async refreshExtras(): Promise<void> {
    if (this.isLoading) return;
    this.isLoading = true;
    try {
      const data = await invoke<HardwareExtras>("get_hardware_extras");
      this.extras = data;
      this.hardware.kbBacklightSupported.set(data.kb_backlight.supported);
      this.hardware.kbBacklightPercent.set(data.kb_backlight.percent);
      if (data.switches.tablet_angle !== null) {
        this.angleInput = data.switches.tablet_angle;
      }
      if (data.switches.tablet_hysteresis !== null) {
        this.hysInput = data.switches.tablet_hysteresis;
      }
    } catch (error) {
      this.hardware.notify("error", String(error));
    } finally {
      this.isLoading = false;
      this.cdr.detectChanges();
    }
  }

  getLedLabelKey(name: string): string {
    if (name === "power") return "hardware.ledPower";
    if (name === "left") return "hardware.ledLeft";
    return "hardware.ledRight";
  }

  getColorLabelKey(color: string): string {
    if (color === "white") return "hardware.ledWhite";
    if (color === "amber") return "hardware.ledAmber";
    if (color === "off") return "hardware.ledOff";
    return "hardware.ledAuto";
  }

  async setLed(name: string, mode: string): Promise<void> {
    try {
      await invoke("set_chassis_led", { name, mode });
      if (mode !== "off") {
        this.hardware.chassisLedNightMode.set(false);
        void invoke("local_storage", {
          function: "save",
          option: "chassis_led_night_mode",
          value: "false",
        }).catch(() => {});
      }
      this.hardware.notify(
        "success",
        `${this.i18n.translate(this.getLedLabelKey(name))}: ${this.i18n.translate(this.getColorLabelKey(mode))}`
      );
    } catch (error) {
      this.hardware.notify("error", String(error));
    }
  }

  async applyTabletAngle(angle = this.angleInput, hysteresis = this.hysInput): Promise<void> {
    const a = Math.round(Number(angle));
    const h = Math.round(Number(hysteresis));
    try {
      await invoke("set_tablet_mode_angle", { angle: a, hysteresis: h });
      this.angleInput = a;
      this.hysInput = h;
      this.hardware.notify("success", this.i18n.translate("hardware.angleUpdated"));
      await this.refreshExtras();
    } catch (error) {
      this.hardware.notify("error", String(error));
    }
  }
}
