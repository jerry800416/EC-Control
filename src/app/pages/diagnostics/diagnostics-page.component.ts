import { ChangeDetectorRef, Component, OnInit, inject } from "@angular/core";
import { invoke } from "@tauri-apps/api/core";
import { TranslatePipe } from "../../i18n/translate.pipe";
import { I18nService } from "../../i18n/i18n.service";
import { HardwareStateService } from "../../services/hardware-state.service";

interface DiagnosticItem {
  value: string;
  labelKey: string;
  requires?: "ectool" | "cbmem";
}

interface DiagnosticGroup {
  titleKey: string;
  items: DiagnosticItem[];
}

@Component({
  selector: "app-diagnostics-page",
  imports: [TranslatePipe],
  templateUrl: "./diagnostics-page.component.html",
  styleUrl: "./diagnostics-page.component.scss",
})
export class DiagnosticsPageComponent implements OnInit {
  readonly hardware = inject(HardwareStateService);
  readonly i18n = inject(I18nService);
  private readonly cdr = inject(ChangeDetectorRef);

  selected = "Application Log";
  output = "";
  isLoading = false;
  cbmemAvailable = true;
  ectoolAvailable = true;

  readonly groups: DiagnosticGroup[] = [
    {
      titleKey: "diagnostics.groupLogs",
      items: [
        { value: "Application Log", labelKey: "diagnostics.appLog" },
        {
          value: "Power Delivery Information",
          labelKey: "diagnostics.powerDeliveryInfo",
          requires: "ectool",
        },
      ],
    },
    {
      titleKey: "diagnostics.groupEc",
      items: [
        { value: "Battery Information", labelKey: "diagnostics.batteryInfo", requires: "ectool" },
        { value: "EC Console Log", labelKey: "diagnostics.ecConsoleLog", requires: "ectool" },
        { value: "EC Chip Information", labelKey: "diagnostics.ecChipInfo", requires: "ectool" },
        { value: "SPI Information", labelKey: "diagnostics.spiInfo", requires: "ectool" },
        {
          value: "EC Protocol Information",
          labelKey: "diagnostics.ecProtocolInfo",
          requires: "ectool",
        },
        {
          value: "Temperature Sensor Information",
          labelKey: "diagnostics.temperatureSensorInfo",
          requires: "ectool",
        },
      ],
    },
    {
      titleKey: "diagnostics.groupFirmware",
      items: [
        { value: "Boot Timestraps", labelKey: "diagnostics.timestraps", requires: "cbmem" },
        { value: "Coreboot Log", labelKey: "diagnostics.corebootLog", requires: "cbmem" },
        {
          value: "Coreboot Extended Log",
          labelKey: "diagnostics.corebootExtendedLog",
          requires: "cbmem",
        },
      ],
    },
    {
      titleKey: "diagnostics.groupCbi",
      items: [
        { value: "cbi0", labelKey: "diagnostics.boardVersion", requires: "ectool" },
        { value: "cbi1", labelKey: "diagnostics.oemId", requires: "ectool" },
        { value: "cbi2", labelKey: "diagnostics.skuId", requires: "ectool" },
        { value: "cbi3", labelKey: "diagnostics.dramPartNumber", requires: "ectool" },
        { value: "cbi4", labelKey: "diagnostics.oemName", requires: "ectool" },
        { value: "cbi5", labelKey: "diagnostics.modelId", requires: "ectool" },
        { value: "cbi6", labelKey: "diagnostics.firmwareConfig", requires: "ectool" },
        { value: "cbi7", labelKey: "diagnostics.pcbVendor", requires: "ectool" },
        { value: "cbi8", labelKey: "diagnostics.ssfc", requires: "ectool" },
        { value: "cbi9", labelKey: "diagnostics.rewordId", requires: "ectool" },
        { value: "cbi10", labelKey: "diagnostics.factoryCalibration", requires: "ectool" },
      ],
    },
  ];

  async ngOnInit(): Promise<void> {
    void this.loadSelected("Application Log");
    const [os, hello, cbmemVer] = await Promise.all([
      invoke<string>("os").catch(() => "unknown"),
      invoke<string>("execute", {
        program: "ectool",
        arguments: ["hello"],
        reply: true,
      }).catch(() => ""),
      invoke<string>("execute", {
        program: "cbmem",
        arguments: ["-v"],
        reply: true,
      }).catch(() => ""),
    ]);
    this.ectoolAvailable = hello.toLowerCase().trim() === "ec says hello!";
    this.cbmemAvailable = os !== "macOS" && cbmemVer.toLowerCase().trim().startsWith("cbmem");
    this.cdr.detectChanges();
  }

  isDisabled(item: DiagnosticItem): boolean {
    if (item.requires === "ectool") return !this.ectoolAvailable;
    if (item.requires === "cbmem") return !this.cbmemAvailable;
    return false;
  }

  async loadSelected(value: string): Promise<void> {
    this.selected = value;
    this.isLoading = true;
    try {
      this.output = await invoke<string>("diagnostics", { selected: value });
    } catch (error) {
      this.output = String(error);
    } finally {
      this.isLoading = false;
      this.cdr.detectChanges();
    }
  }

  async copyOutput(): Promise<void> {
    try {
      await invoke("copy", { text: this.output });
      this.hardware.notify("success", this.i18n.translate("diagnostics.copied"));
    } catch (error) {
      this.hardware.notify("error", String(error));
    }
  }

  saveOutput(): void {
    if (!this.selected) return;
    void invoke("save", { filename: this.selected, content: this.output });
  }

  async clearAppLog(): Promise<void> {
    try {
      this.output = await invoke<string>("clear_app_log");
      this.hardware.notify("success", this.i18n.translate("diagnostics.logCleared"));
      this.cdr.detectChanges();
    } catch (error) {
      this.hardware.notify("error", String(error));
    }
  }
}
