import {
  ChangeDetectorRef,
  Component,
  OnDestroy,
  OnInit,
  ViewChild,
  effect,
  inject,
} from "@angular/core";
import { FormsModule } from "@angular/forms";
import { BaseChartDirective } from "ng2-charts";
import { Chart, ChartConfiguration } from "chart.js/auto";
import DragData from "chartjs-plugin-dragdata";
import { TranslatePipe } from "../../i18n/translate.pipe";
import { I18nService } from "../../i18n/i18n.service";
import { ThemeService } from "../../services/theme.service";
import { HardwareStateService } from "../../services/hardware-state.service";

Chart.register(DragData);

@Component({
  selector: "app-fan-curves-page",
  imports: [BaseChartDirective, FormsModule, TranslatePipe],
  templateUrl: "./fan-curves-page.component.html",
  styleUrl: "./fan-curves-page.component.scss",
})
export class FanCurvesPageComponent implements OnInit, OnDestroy {
  readonly hardware = inject(HardwareStateService);
  readonly theme = inject(ThemeService);
  readonly i18n = inject(I18nService);
  private readonly cdr = inject(ChangeDetectorRef);

  @ViewChild("curveChart") curveChart?: BaseChartDirective;
  @ViewChild("tempChart") tempChart?: BaseChartDirective;
  @ViewChild("rpmChart") rpmChart?: BaseChartDirective;

  selectedProfileName = "Default";
  newProfileName = "";
  editingIndex: number | null = null;
  editingName = "";
  isApplying = false;

  // Telemetry recording (reads from HardwareStateService without extra ectool calls)
  sampleIntervalMs = 1000;
  isCollecting = false;
  showAllData = false;
  private sampleTimer?: ReturnType<typeof setInterval>;
  private sampleStep = 0;
  private allLabels: string[] = [];
  private allTemps: number[] = [];
  private allRpms: number[] = [];

  curveData: ChartConfiguration["data"] = {
    labels: [
      "30°C",
      "35°C",
      "40°C",
      "45°C",
      "50°C",
      "55°C",
      "60°C",
      "65°C",
      "70°C",
      "75°C",
      "80°C",
      "85°C",
      "90°C",
    ],
    datasets: [
      {
        data: [0, 10, 25, 40, 60, 80, 95, 100, 100, 100, 100, 100, 100],
        label: "",
        backgroundColor: "rgba(59, 130, 246, 0.16)",
        borderColor: "#3b82f6",
        pointBackgroundColor: "#3b82f6",
        pointBorderColor: "#ffffff",
        pointBorderWidth: 2,
        pointRadius: 5,
        pointHoverRadius: 7,
        pointHitRadius: 18,
        fill: "origin",
        tension: 0.25,
      },
    ],
  };

  curveOptions: ChartConfiguration["options"] = this.buildCurveOptions(true);

  tempTelemetryData: ChartConfiguration["data"] = {
    labels: [],
    datasets: [
      {
        data: [],
        label: "",
        borderColor: "#f59e0b",
        backgroundColor: "rgba(245, 158, 11, 0.14)",
        fill: "origin",
        tension: 0.25,
        pointRadius: 2,
      },
    ],
  };

  rpmTelemetryData: ChartConfiguration["data"] = {
    labels: [],
    datasets: [
      {
        data: [],
        label: "",
        borderColor: "#06b6d4",
        backgroundColor: "rgba(6, 182, 212, 0.14)",
        fill: "origin",
        tension: 0.25,
        pointRadius: 2,
      },
    ],
  };

  tempTelemetryOptions: ChartConfiguration["options"] = this.buildTelemetryOptions(true, 100);
  rpmTelemetryOptions: ChartConfiguration["options"] = this.buildTelemetryOptions(true);

  constructor() {
    effect(() => {
      const dark = this.theme.resolvedTheme() === "dark";
      this.i18n.currentLanguage();
      this.applyChartThemeAndLabels(dark);
    });
  }

  async ngOnInit(): Promise<void> {
    if (this.hardware.profiles().length === 0) {
      await this.hardware.reloadProfiles().catch(() => []);
    }
    const list = this.hardware.profiles();
    const initial = list.find((p) => p.selected) ?? list[0];
    if (initial) {
      this.loadCurveProfile(initial.name);
    }
    this.applyChartThemeAndLabels(this.theme.resolvedTheme() === "dark");
    this.cdr.detectChanges();
  }

  ngOnDestroy(): void {
    if (this.sampleTimer) {
      clearInterval(this.sampleTimer);
    }
  }

  private buildCurveOptions(dark: boolean): ChartConfiguration["options"] {
    const gridColor = dark ? "rgba(255,255,255,0.08)" : "rgba(15,23,42,0.09)";
    const tickColor = dark ? "#94a3b8" : "#475569";
    return {
      responsive: true,
      maintainAspectRatio: false,
      scales: {
        y: {
          min: 0,
          max: 100,
          ticks: {
            color: tickColor,
            callback: (val) => `${val}%`,
          },
          grid: { color: gridColor },
        },
        x: {
          ticks: { color: tickColor },
          grid: { color: gridColor },
        },
      },
      plugins: {
        legend: { display: false },
        dragData: {
          round: 0,
          onDragStart: (_e: unknown, datasetIndex: number, index: number) => {
            if (datasetIndex === 0 && (index === 0 || index === 11 || index === 12)) {
              return false;
            }
            return true;
          },
          onDragEnd: () => {
            this.curveChart?.update();
          },
        },
      },
    };
  }

  private buildTelemetryOptions(dark: boolean, maxY?: number): ChartConfiguration["options"] {
    const gridColor = dark ? "rgba(255,255,255,0.08)" : "rgba(15,23,42,0.09)";
    const tickColor = dark ? "#94a3b8" : "#475569";
    return {
      responsive: true,
      maintainAspectRatio: false,
      animation: false,
      scales: {
        y: {
          min: 0,
          ...(maxY ? { max: maxY } : {}),
          ticks: { color: tickColor },
          grid: { color: gridColor },
        },
        x: {
          ticks: { color: tickColor },
          grid: { color: gridColor },
        },
      },
      plugins: {
        legend: { display: false },
      },
    };
  }

  private applyChartThemeAndLabels(dark: boolean): void {
    const accent = dark ? "#3b82f6" : "#2563eb";
    const accentFill = dark ? "rgba(59, 130, 246, 0.16)" : "rgba(37, 99, 235, 0.12)";
    const pointBorder = dark ? "#181f2b" : "#ffffff";

    this.curveData.datasets[0].label = this.i18n.translate("fan.speedPercentage");
    this.curveData.datasets[0].borderColor = accent;
    this.curveData.datasets[0].backgroundColor = accentFill;
    Object.assign(this.curveData.datasets[0], {
      pointBackgroundColor: accent,
      pointBorderColor: pointBorder,
    });
    this.curveOptions = this.buildCurveOptions(dark);

    this.tempTelemetryData.datasets[0].label = this.i18n.translate("fan.cpuTemperaturesCelsius");
    this.rpmTelemetryData.datasets[0].label = this.i18n.translate("fan.speedRpm");
    this.tempTelemetryOptions = this.buildTelemetryOptions(dark, 100);
    this.rpmTelemetryOptions = this.buildTelemetryOptions(dark);

    this.curveChart?.update();
    this.tempChart?.update();
    this.rpmChart?.update();
  }

  loadCurveProfile(name: string): void {
    const prof = this.hardware.profiles().find((p) => p.name === name);
    if (!prof) return;
    this.selectedProfileName = prof.name;
    this.curveData.datasets[0].data = [...prof.array];
    this.curveChart?.update();
  }

  private getCurveValues(): number[] | null {
    const data = this.curveData.datasets[0].data;
    if (
      data.length !== 13 ||
      !data.every((v) => typeof v === "number" && Number.isInteger(v) && v >= 0 && v <= 100)
    ) {
      return null;
    }
    return [...data] as number[];
  }

  async saveCurve(): Promise<void> {
    const array = this.getCurveValues();
    if (!array) {
      this.hardware.notify("error", this.i18n.translate("fan.invalidCurve"));
      return;
    }
    await this.hardware.saveCurveOnly(this.selectedProfileName, array);
  }

  async saveAndApply(): Promise<void> {
    if (this.isApplying) return;
    const array = this.getCurveValues();
    if (!array) {
      this.hardware.notify("error", this.i18n.translate("fan.invalidCurve"));
      return;
    }
    this.isApplying = true;
    try {
      await this.hardware.saveAndApplyProfile(this.selectedProfileName, array);
    } finally {
      this.isApplying = false;
      this.cdr.detectChanges();
    }
  }

  isBuiltIn(name: string): boolean {
    return name === "Default" || name === "Aggressive" || name === "Quiet";
  }

  async createProfile(): Promise<void> {
    const name = this.newProfileName.trim();
    if (!name) return;
    const ok = await this.hardware.addProfile(name);
    if (ok) {
      this.newProfileName = "";
      this.loadCurveProfile(name);
      this.cdr.detectChanges();
    }
  }

  startRename(index: number, currentName: string): void {
    this.editingIndex = index;
    this.editingName = currentName;
  }

  async commitRename(index: number): Promise<void> {
    const newName = this.editingName.trim();
    const oldName = this.hardware.profiles()[index]?.name;
    this.editingIndex = null;
    if (!newName || !oldName || newName === oldName) return;
    const ok = await this.hardware.renameProfile(index, newName);
    if (ok && this.selectedProfileName === oldName) {
      this.selectedProfileName = newName;
    }
  }

  async removeProfile(index: number): Promise<void> {
    const target = this.hardware.profiles()[index];
    if (!target || this.isBuiltIn(target.name)) return;
    await this.hardware.deleteProfile(index);
    const list = this.hardware.profiles();
    if (this.selectedProfileName === target.name && list.length > 0) {
      this.loadCurveProfile(list[0].name);
    }
  }

  toggleCollect(): void {
    if (this.isCollecting) {
      this.isCollecting = false;
      if (this.sampleTimer) {
        clearInterval(this.sampleTimer);
        this.sampleTimer = undefined;
      }
      return;
    }
    this.isCollecting = true;
    this.recordSample();
    this.sampleTimer = setInterval(() => this.recordSample(), this.sampleIntervalMs);
  }

  onIntervalChange(): void {
    if (this.isCollecting) {
      if (this.sampleTimer) clearInterval(this.sampleTimer);
      this.sampleTimer = setInterval(() => this.recordSample(), this.sampleIntervalMs);
    }
  }

  private recordSample(): void {
    const temp = this.hardware.activeTemp();
    const rpm = this.hardware.fanRpm();
    if (temp === null && rpm === null) return;
    this.sampleStep += Math.max(1, Math.round(this.sampleIntervalMs / 1000));
    this.allLabels.push(`${this.sampleStep}s`);
    this.allTemps.push(temp ?? 0);
    this.allRpms.push(rpm ?? 0);
    this.syncTelemetryView();
  }

  toggleShowAll(): void {
    this.showAllData = !this.showAllData;
    this.syncTelemetryView();
  }

  clearTelemetry(): void {
    this.sampleStep = 0;
    this.allLabels = [];
    this.allTemps = [];
    this.allRpms = [];
    this.syncTelemetryView();
  }

  private syncTelemetryView(): void {
    const labels = this.showAllData ? this.allLabels : this.allLabels.slice(-10);
    const temps = this.showAllData ? this.allTemps : this.allTemps.slice(-10);
    const rpms = this.showAllData ? this.allRpms : this.allRpms.slice(-10);
    this.tempTelemetryData.labels = [...labels];
    this.tempTelemetryData.datasets[0].data = [...temps];
    this.rpmTelemetryData.labels = [...labels];
    this.rpmTelemetryData.datasets[0].data = [...rpms];
    this.tempChart?.update();
    this.rpmChart?.update();
    this.cdr.detectChanges();
  }
}
