import { Routes } from "@angular/router";
import { AppShellComponent } from "./shell/app-shell.component";
import { DashboardComponent } from "./pages/dashboard/dashboard.component";
import { FanCurvesPageComponent } from "./pages/fan-curves/fan-curves-page.component";
import { PowerBatteryComponent } from "./pages/power-battery/power-battery.component";
import { HardwareComponent } from "./pages/hardware/hardware.component";
import { DiagnosticsPageComponent } from "./pages/diagnostics/diagnostics-page.component";
import { SettingsPageComponent } from "./pages/settings/settings-page.component";

export const routes: Routes = [
  {
    path: "",
    component: AppShellComponent,
    children: [
      { path: "", component: DashboardComponent },
      { path: "fan-curves", component: FanCurvesPageComponent },
      { path: "power", component: PowerBatteryComponent },
      { path: "hardware", component: HardwareComponent },
      { path: "diagnostics", component: DiagnosticsPageComponent },
      { path: "settings", component: SettingsPageComponent },
    ],
  },
  { path: "**", redirectTo: "/" },
];
