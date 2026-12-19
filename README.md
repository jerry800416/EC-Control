<div align="center">

<img src="src/assets/app-icon.png" width="96" height="96" alt="EC Control" />

# EC Control

**A thermal, power, and hardware control center built for Chromebooks running Windows (ChromeOS EC)**

Deeply optimized and hardware-verified on the **HP Elite Dragonfly Chromebook (`redrix`)**

Windows 10 / 11 · Tauri 2 + Rust · Angular 22 · Dark / Light Themes · 繁體中文 / 简体中文 / English

🌐 **English** · [繁體中文](README.zh-TW.md) · [简体中文](README.zh-CN.md)

</div>

---

## Design Purpose & Hardware Compatibility

Chromebooks converted to Windows still rely on their built-in ChromeOS Embedded Controller (EC) for fan control, battery charging logic, keyboard backlighting, chassis LEDs, and hinge/tablet-mode detection. Because Windows cannot manage these controls natively, users normally have to run manual `ectool` commands.

**EC Control** brings these low-level capabilities into a clean, reliable single-window desktop app, tailored specifically around the **HP Elite Dragonfly Chromebook (`redrix`)** hardware layout and everyday needs (Fan 0 RPM telemetry, anti-jitter hysteresis, Battery Sustainer charge band limits, dual USB-C PD diagnostics, chassis LED night mode, magnetic USI stylus wireless charging status, and tablet flip-angle tuning).

### Verified Hardware Support — HP Elite Dragonfly Chromebook (`redrix`)

| Component | Status | Notes |
| --- | :---: | --- |
| EC Thermal Sensors | Full Support | Live readings for `DDR`, `SOC`, `Charger`, and `Regulator` |
| Fan Control & RPM | Full Support | Fan 0 RPM & PWM duty readout, 13-point curve editor, and anti-jitter hysteresis |
| Battery & Charge Protection | Full Support | Health, cycles, live wattage, and EC Battery Sustainer 5% charge band |
| USB-C Power Delivery | Full Support | Dual-port (Port 0 / Port 1) negotiated wattage, PD revision, polarity, PDOs, and port priority |
| Keyboard Backlight | Full Support | 0%–100% single-color brightness, startup memory, and AC/DC auto-sync |
| Chassis Indicator LEDs | Full Support | Per-LED control (Power, Left, Right) plus one-click Night Mode |
| USI Stylus Wireless Charger | Full Support | Magnetic charging bay state, battery level, firmware version, and error codes (`pchg 0`) |
| Lid & Tablet Mode | Full Support | Live hinge switch status plus customizable trigger angle and hysteresis |
| Keyboard Remapping | Intentionally Locked | Kept disabled/read-only to avoid risking Windows keyboard driver config stability |

> Other ChromeOS EC laptops running Windows with `crosec` / `ectool` installed are also supported. EC Control probes hardware capabilities automatically and labels unavailable features as `"Not supported on this hardware"` without crashing or issuing invalid commands.

---

## Key Features

- **Dashboard**: Live control temperature, Fan 0 RPM, fan mode & PWM duty, AC/battery status, all EC thermal sensor bars, quick profile switching, and handy hardware shortcuts.
- **Fan Curves**: Interactive drag-and-drop curve editor (13 control points spanning `30°C` to `90°C`), built-in (`Default` / `Aggressive` / `Quiet`) and custom profiles, anti-jitter hysteresis (`0–5°C`), and a live telemetry recorder.
- **Battery & PD**: Battery health, cycle count, design/full/remaining capacity, voltage/current/wattage, EC Battery Sustainer 5% charge limit band, charging mode & collapsed advanced controls, plus dual USB-C PD negotiation details and charge port priority.
- **Hardware**: Chassis indicator LEDs with one-click Night Mode, keyboard backlight slider & presets (with startup memory and AC/DC sync), USI stylus wireless charger readout, lid/tablet-mode switches and flip trigger angle tuning, and an intentionally locked read-only keyboard remapping notice.
- **Diagnostics**: Categorized viewer for the rotating application log (`app.log`), Power Delivery, EC chip/console/protocol, thermal sensors, Coreboot logs, and board info (CBI) with refresh, copy, clear, and save-to-file actions.
- **Settings**: Dark / Light / System theme switcher, trilingual UI, window zoom (75%–150%), startup & tray options, AC/DC auto fan switching, and temperature sensor selection.
- **System Tray Integration**: Hover tooltip displaying live temperature, fan mode, and PWM duty; right-click menu to quickly switch between Auto / Quiet / Default / Aggressive / Max / Off.
- **Reliability**: Serialized EC command lock to prevent concurrent access conflicts, transient error retries, 10-second fan duty keepalive deduplication, and automatic fallback to `EC Auto (fallback)` when sensor reads repeatedly fail.

---

## Usage Guide

### 1. First Launch & Prerequisites

1. **Run as Administrator**: Accessing the ChromeOS EC interface on Windows requires elevated privileges.
2. **Verify `ectool.exe` is available**: The default path is `C:\Program Files\crosec\ectool.exe`. If the `"ECTOOL BINARY NOT FOUND"` banner appears at the top, verify that the `crosec` driver and utilities are properly installed.
3. **Choose appearance & language**: Click the theme button in the bottom-left sidebar to cycle between **Dark / Light / System**, or open **Settings → Appearance & Language** to pick your language (繁體中文 / 简体中文 / English) and zoom level (75%–150%).

### 2. Dashboard & Theme Switching

- **Top-right live status pills** stay visible on every page so you can always monitor the active control temperature, Fan 0 RPM, fan mode, and PWM duty percentage.
- On the **Dashboard**, switch fan modes with one click (**Auto / Off / Max / Custom**), choose from **Quick Profiles**, or toggle keyboard backlight and Night Mode right from **Quick Controls**.
- When minimized to the system tray, hover over the icon for live temperature/mode status or right-click to switch fan profiles immediately.

<table>
  <tr>
    <td align="center" width="50%">
      <img src="docs/screenshots/en/dashboard-dark.png" alt="Dashboard (Dark Theme)" width="100%" /><br />
      <sub><b>Dashboard (Dark Theme)</b></sub>
    </td>
    <td align="center" width="50%">
      <img src="docs/screenshots/en/dashboard-light.png" alt="Dashboard (Light Theme)" width="100%" /><br />
      <sub><b>Dashboard (Light Theme)</b></sub>
    </td>
  </tr>
</table>

### 3. Custom Fan Curves & Anti-Jitter Hysteresis

1. Open **Fan Curves**, select a built-in profile (`Default` / `Aggressive` / `Quiet`) from the dropdown, or type a name under **Profiles** and click **Add Profile**.
2. Drag any of the **13 control points** (`30°C` to `90°C`) directly on the chart to shape your target duty curve.
3. Click **Save and Apply** to write and activate the curve immediately (or **Save** to store edits without switching).
4. Configure **Anti-Jitter Hysteresis** (`0–5°C`; **`2°C–3°C`** is recommended for everyday use):
   - **Ramps up immediately** when temperature rises under load.
   - **Waits for temperature to drop by the hysteresis margin** before slowing down, preventing annoying fan cycling near threshold points.
5. Scroll down to **Live Telemetry** to pick a sampling interval (1 s / 5 s / 10 s) and click **Collect Data** to track temperature and Fan 0 RPM over time.

<p align="center">
  <img src="docs/screenshots/en/fan-curves.png" alt="Fan Curves and Anti-Jitter Hysteresis" width="92%" />
</p>

### 4. Settings, AC/DC Auto Switching & Tray Behavior

1. Under **Settings → Appearance & Language**, choose **Light / Dark / System**, interface language, and zoom level (75%–150%).
2. Under **Startup & System Tray**, configure:
   - Start Custom Fan Curves On App Startup
   - Main Window Minimizes To Tray On Exit
   - Start App in System Tray
   - Start App On Boot
3. Enable **AC / Battery Auto Fan Switching** and choose separate targets for:
   - **When Plugged In (AC)** (e.g., `Default` or `Aggressive`)
   - **When On Battery (DC)** (e.g., `Quiet`)
4. Under **Temperature Sensors**, choose which sensors are monitored and select either a specific sensor or **Highest selected temperature (default)** to drive custom fan curves.

<p align="center">
  <img src="docs/screenshots/en/settings.png" alt="Settings and AC/DC Auto Fan Switching" width="92%" />
</p>

### 5. Battery Protection & USB-C Power Delivery

1. Open **Battery & PD** to inspect battery health, cycle count, design capacity, last full charge, remaining capacity, voltage, current, live wattage, and input current limit.
2. Under **Charge Protection**, click **`80%`** / **`90%`** or enter a custom limit (`5–100%`) and click **Apply Limit**:
   - ChromeOS EC Battery Sustainer maintains the battery inside **`[limit - 5%, limit]`** (e.g., setting `80%` keeps charge between **`75%` and `80%`**).
   - Before heading out on battery, click **Remove limit** to resume charging to 100%.
3. For **Charging Mode**, stick with **Normal** or **Idle (Pause)** for daily use. **Advanced Controls (Use with Caution)** stays collapsed by default because forced discharge and custom current limits can stress the battery or adapter.
4. Scroll to **USB-C Power Delivery** to view Port 0 and Port 1 negotiated voltage/current/wattage, max rating, role, PD revision, polarity, and advertised charger PDOs, and switch **Charge Port Priority** (`Auto` / `Port 0` / `Port 1`).

<p align="center">
  <img src="docs/screenshots/en/power-battery.png" alt="Battery Health, Charge Protection, and USB-C PD" width="92%" />
</p>

### 6. Hardware Controls

Open **Hardware** to manage onboard peripherals in one place:

- **Chassis Indicator LEDs**: Toggle **Night Mode (All LEDs Off)** at night, or override **Power LED**, **Left Port LED**, and **Right Port LED** individually (`Auto` / `Off` / `White` / `Amber`).
- **Keyboard Backlight**: Adjust brightness with the slider or presets (0% / 25% / 50% / 75% / 100%), and optionally enable **Remember brightness on app startup** and **Auto-adjust brightness on AC / Battery**.
- **USI Stylus Wireless Charger**: Inspect magnetic bay charging state, stylus battery percentage, firmware version, and error codes (`pchg 0`).
- **Lid & Tablet Mode**: Monitor hinge switches and tune **Trigger Angle (°)** (`100°–360°`) and **Hysteresis (°)** (`0°–45°`). Click **Disable Flip (360°)** to prevent accidental tablet-mode triggers when laid flat, or **Default (180° / 20°)** to restore defaults.
- **Keyboard Remapping (Locked)**: Driver-level keyboard remapping is intentionally kept read-only/disabled to avoid risking Windows keyboard driver configuration changes.

<p align="center">
  <img src="docs/screenshots/en/hardware.png" alt="Hardware Controls: LEDs, Backlight, Stylus, and Tablet Angle" width="92%" />
</p>

### 7. Diagnostics & FAQ

Open **Diagnostics** to browse the **Application Log**, Power Delivery Information, EC hardware outputs (Battery, EC Console, EC Chip, SPI, EC Protocol, Temperature Sensors), Firmware & Coreboot logs, and Board Info (CBI). Use the top toolbar to **Refresh**, **Copy**, **Save to Files**, or **Clear Log** (for the Application Log).

<p align="center">
  <img src="docs/screenshots/en/diagnostics.png" alt="Diagnostics and Application Log Viewer" width="92%" />
</p>

**FAQ**

- **Q: What should I do if `"ECTOOL BINARY NOT FOUND"` appears?**  
  Confirm `C:\Program Files\crosec\ectool.exe` exists and that EC Control is launched as Administrator.
- **Q: I set an 80% charge limit — why does charging only resume at 75%?**  
  That is normal ChromeOS EC Battery Sustainer behavior. Maintaining a `[limit - 5%, limit]` hysteresis band prevents repeated micro-charging cycles between 79% and 80%.
- **Q: Could my laptop overheat if a sensor read fails while using a custom fan curve?**  
  No. After consecutive read failures or if the configured sensor becomes unavailable, EC Control logs a warning and falls back to **EC Auto (fallback)** until readings recover.
- **Q: Why are Administrator privileges required?**  
  Accessing the `crosec` driver and ChromeOS EC interface on Windows requires elevated permissions; standard user accounts cannot read sensors or adjust fan duty.

---

## Tech Stack

- **Desktop Framework**: Tauri 2
- **Backend Core**: Rust
- **Frontend UI**: Angular 22, TypeScript, SCSS
- **Charts & Icons**: Chart.js (with `chartjs-plugin-dragdata`), Bootstrap 5, Bootstrap Icons

---

## System Requirements

### Runtime

- Windows 10 / Windows 11 (64-bit)
- Installed `crosec` EC driver and `ectool.exe` (default path: `C:\Program Files\crosec\ectool.exe`)
- Administrator privileges

### Development & Build

- Node.js & npm
- Rust (stable)
- Visual Studio C++ Build Tools & Windows SDK

---

## Development & Build

```powershell
# Install frontend dependencies
npm install

# Run in dev mode (from an elevated terminal)
npm run tauri dev

# Build Angular production frontend
npm run build

# Run Rust unit tests
cargo test --manifest-path src-tauri/Cargo.toml --all-features

# Build Windows installers (MSI / NSIS)
npm run tauri build
```

---

## Project Structure

```text
.
├── README.md                 # English documentation (default)
├── README.zh-TW.md           # Traditional Chinese documentation (繁體中文)
├── README.zh-CN.md           # Simplified Chinese documentation (简体中文)
├── docs/
│   └── screenshots/
│       ├── zh-TW/            # Traditional Chinese live screenshots
│       ├── zh-CN/            # Simplified Chinese live screenshots
│       └── en/               # English live screenshots
├── src/
│   ├── assets/               # Application icon (app-icon.png)
│   └── app/
│       ├── shell/            # Window shell, sidebar, and live status header
│       ├── pages/            # Dashboard, Fan Curves, Battery & PD, Hardware, Diagnostics, Settings
│       ├── services/         # Centralized hardware polling and theme services
│       └── i18n/             # 繁體中文 / 简体中文 / English translation dictionaries
└── src-tauri/
    ├── icons/                # Windows and cross-platform icons
    └── src/
        ├── main.rs           # Tauri entry point, system tray, and commands
        ├── hardware.rs       # Battery, USB-C PD, backlight, LED, stylus, and switch parsers
        ├── custom_fan.rs     # Fan curve interpolation, hysteresis, and keepalive deduplication
        ├── temps.rs          # EC thermal sensor reader and parser
        ├── execute.rs        # EC command runner and serialization lock
        ├── app_log.rs        # Rotating local application logger
        └── keyboard_remap.rs # Windows keyboard remapping I/O
```

---

## Local Data & Logs

- **Application Log**: `%LOCALAPPDATA%\com.eccontrol.app\logs\app.log` (automatically rotates to `app.log.1` when size limit is reached)
- **User Preferences**: Stored in the local app storage (fan curves, hysteresis, theme, language, and hardware preferences)

---

## License & Disclaimer

Licensed under [GPL-3.0](LICENSE).

This software is provided "as is", without warranty of any kind. Improper fan curve, power, or Embedded Controller (EC) adjustments may cause overheating, instability, or hardware issues — please use with care and understanding of the risks.
