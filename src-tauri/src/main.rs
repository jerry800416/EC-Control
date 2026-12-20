// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod activity_light;
mod app_log;
mod custom_fan;
mod execute;
mod get_all_windows;
mod hardware;
mod helper;
mod keyboard_remap;
mod open_window;
mod save_to_files;
mod save_to_local;
mod temps;

//external crates
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Mutex;
use std::time::SystemTime;
use tauri::image::Image;
use tauri::menu::{IconMenuItemBuilder, Menu, MenuBuilder, MenuItemBuilder};
use tauri::tray::{MouseButton, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, EventTarget, Manager};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use tauri_plugin_clipboard_manager::ClipboardExt;

#[cfg(target_os = "windows")]
use winreg::enums::*;
#[cfg(target_os = "windows")]
use winreg::RegKey;

struct AppLanguage(Mutex<String>);
struct FanDutyCache(Mutex<Option<(u8, SystemTime)>>);
struct FanHysteresisState(Mutex<Option<u16>>);

const KB_MODE_UNKNOWN: u8 = 0;
const KB_MODE_NATIVE: u8 = 1;
const KB_MODE_RAW_PWM: u8 = 2;
static KB_BACKLIGHT_MODE: AtomicU8 = AtomicU8::new(KB_MODE_UNKNOWN);

fn normalize_language(language: &str) -> String {
    match language {
        "zh-TW" | "zh-CN" => language.to_string(),
        _ => "en".to_string(),
    }
}

fn current_language(state: &AppLanguage) -> String {
    state
        .0
        .lock()
        .map(|language| normalize_language(&language))
        .unwrap_or_else(|_| "en".to_string())
}

fn window_title(language: &str, label: &str) -> String {
    match (language, label) {
        ("zh-TW", "main") => "EC 控制中心".to_string(),
        ("zh-TW", "Custom_Fans") => "自訂風扇曲線".to_string(),
        ("zh-TW", "Battery") => "電池控制".to_string(),
        ("zh-TW", "Keyboard_extra") => "鍵盤".to_string(),
        ("zh-TW", "Diagnostics") => "診斷".to_string(),
        ("zh-TW", "Settings") => "設定".to_string(),
        ("zh-CN", "main") => "EC 控制中心".to_string(),
        ("zh-CN", "Custom_Fans") => "自定义风扇曲线".to_string(),
        ("zh-CN", "Battery") => "电池控制".to_string(),
        ("zh-CN", "Keyboard_extra") => "键盘".to_string(),
        ("zh-CN", "Diagnostics") => "诊断".to_string(),
        ("zh-CN", "Settings") => "设置".to_string(),
        (_, "main") => "EC Control".to_string(),
        (_, "Custom_Fans") => "Custom Fan Curves".to_string(),
        (_, "Battery") => "Battery Controls".to_string(),
        (_, "Keyboard_extra") => "Keyboard".to_string(),
        (_, "Diagnostics") => "Diagnostics".to_string(),
        (_, "Settings") => "Settings".to_string(),
        (_, other) => other.to_string(),
    }
}

fn tray_texts(language: &str) -> (&'static str, &'static str, &'static str, &'static str) {
    match language {
        "zh-TW" => (
            "EC 控制中心",
            "顯示",
            "隱藏",
            "結束",
        ),
        "zh-CN" => (
            "EC 控制中心",
            "显示",
            "隐藏",
            "退出",
        ),
        _ => (
            "EC Control",
            "Show",
            "Hide",
            "Quit",
        ),
    }
}

fn tray_fan_texts(
    language: &str,
) -> (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
) {
    match language {
        "zh-TW" => (
            "風扇：自動",
            "風扇：安靜",
            "風扇：預設",
            "風扇：積極",
            "風扇：最大",
            "風扇：關閉",
        ),
        "zh-CN" => (
            "风扇：自动",
            "风扇：安静",
            "风扇：默认",
            "风扇：激进",
            "风扇：最大",
            "风扇：关闭",
        ),
        _ => (
            "Fan: Auto",
            "Fan: Quiet",
            "Fan: Default",
            "Fan: Aggressive",
            "Fan: Max",
            "Fan: Off",
        ),
    }
}

fn build_tray_menu(app: &AppHandle, language: &str) -> tauri::Result<Menu<tauri::Wry>> {
    let (app_name, show_text, hide_text, quit_text) = tray_texts(language);
    let (fan_auto_t, fan_quiet_t, fan_default_t, fan_agg_t, fan_max_t, fan_off_t) =
        tray_fan_texts(language);
    let img = IconMenuItemBuilder::new(app_name)
        .id("app")
        .enabled(false)
        .icon(Image::from_bytes(include_bytes!("../icons/icon.png")).unwrap())
        .build(app)?;
    let fan_auto = MenuItemBuilder::new(fan_auto_t).id("fan_auto").build(app)?;
    let fan_quiet = MenuItemBuilder::new(fan_quiet_t).id("fan_quiet").build(app)?;
    let fan_default = MenuItemBuilder::new(fan_default_t).id("fan_default").build(app)?;
    let fan_agg = MenuItemBuilder::new(fan_agg_t).id("fan_aggressive").build(app)?;
    let fan_max = MenuItemBuilder::new(fan_max_t).id("fan_max").build(app)?;
    let fan_off = MenuItemBuilder::new(fan_off_t).id("fan_off").build(app)?;
    let show = MenuItemBuilder::new(show_text).id("show").build(app)?;
    let hide = MenuItemBuilder::new(hide_text).id("hide").build(app)?;
    let quit = MenuItemBuilder::new(quit_text).id("quit").build(app)?;

    MenuBuilder::new(app)
        .item(&img)
        .separator()
        .items(&[&fan_auto, &fan_quiet, &fan_default, &fan_agg, &fan_max, &fan_off])
        .separator()
        .items(&[&show, &hide, &quit])
        .build()
}

fn resolve_tauri_theme(theme: &str) -> Option<tauri::Theme> {
    match theme.trim().to_ascii_lowercase().as_str() {
        "dark" => Some(tauri::Theme::Dark),
        "light" => Some(tauri::Theme::Light),
        _ => None,
    }
}

#[tauri::command]
fn set_window_theme(app: AppHandle, theme: String) -> Result<(), String> {
    let normalized = match theme.trim().to_ascii_lowercase().as_str() {
        "dark" => "dark",
        "light" => "light",
        _ => "system",
    };
    let _ = local_storage("save", "theme", normalized);
    let target = resolve_tauri_theme(normalized);
    for window in app.webview_windows().values() {
        let _ = window.set_theme(target);
    }
    Ok(())
}

#[tauri::command]
fn update_tray_tooltip(app: AppHandle, tooltip: String) {
    if let Some(tray) = app.tray_by_id("main-tray") {
        let _ = tray.set_tooltip(Some(tooltip));
    }
}

fn update_native_language(app: &AppHandle, language: &str) -> Result<(), String> {
    let language = normalize_language(language);
    let menu = build_tray_menu(app, &language).map_err(|error| error.to_string())?;
    if let Some(tray) = app.tray_by_id("main-tray") {
        tray.set_menu(Some(menu))
            .map_err(|error| error.to_string())?;
        tray.set_tooltip(Some(window_title(&language, "main")))
            .map_err(|error| error.to_string())?;
    }

    for window in app.webview_windows().values() {
        let title = window_title(&language, window.label());
        window
            .set_title(&title)
            .map_err(|error| error.to_string())?;
        let _ = window.emit("language-changed", language.clone());
    }

    Ok(())
}

//open windows
#[tauri::command]
async fn open_window(
    handle: tauri::AppHandle,
    window: tauri::Window,
    name: &str,
    width: f64,
    height: f64,
    _zoom: f64,
    state: tauri::State<'_, AppLanguage>,
) -> Result<(), ()> {
    let window_open = get_all_windows::window(&window, name);
    if window_open {
        window.get_webview_window(name).unwrap().show().unwrap();
    } else {
        let language = current_language(&state);
        let title = window_title(&language, name);
        open_window::new_window(&handle, name, name, &title, width, height, true).await;
        #[cfg(windows)]
        {
            setzoom(handle, _zoom);
        }
    }
    Ok(())
}

#[tauri::command]
fn set_language(
    app: AppHandle,
    language: String,
    state: tauri::State<'_, AppLanguage>,
) -> Result<(), String> {
    let language = normalize_language(&language);
    {
        let mut current = state.0.lock().map_err(|error| error.to_string())?;
        *current = language.clone();
    }
    update_native_language(&app, &language)
}

//commands
#[tauri::command]
async fn execute(
    handle: tauri::AppHandle,
    program: String,
    arguments: Vec<String>,
    reply: bool,
) -> String {
    execute::execute_program(&handle, &program, arguments, reply).await
}

#[tauri::command]
async fn get_sensors(handle: tauri::AppHandle) -> String {
    let output = execute::execute_ectool_temps(&handle)
        .await
        .unwrap_or_default();
    temps::parse_ec_temps(&output)
        .into_iter()
        .map(|(name, _)| name)
        .collect::<Vec<_>>()
        .join("\n")
}

#[tauri::command]
async fn diagnostics(handle: tauri::AppHandle, selected: String) -> String {
    let output = match selected.as_str() {
        "Application Log" => app_log::read_all(&handle),
        "Boot Timestraps" => {
            execute::execute_program(&handle, "cbmem", helper::to_vec_string(vec!["-t"]), true)
                .await
        }
        "Coreboot Log" => {
            execute::execute_program(&handle, "cbmem", helper::to_vec_string(vec!["-c1"]), true)
                .await
        }
        "Coreboot Extended Log" => {
            execute::execute_program(&handle, "cbmem", helper::to_vec_string(vec!["-c"]), true)
                .await
        }
        "EC Console Log" => {
            execute::execute_program(
                &handle,
                "ectool",
                helper::to_vec_string(vec!["console"]),
                true,
            )
            .await
        }
        "Battery Information" => {
            execute::execute_program(
                &handle,
                "ectool",
                helper::to_vec_string(vec!["battery"]),
                true,
            )
            .await
        }
        "EC Chip Information" => {
            execute::execute_program(
                &handle,
                "ectool",
                helper::to_vec_string(vec!["chipinfo"]),
                true,
            )
            .await
        }
        "SPI Information" => {
            execute::execute_program(
                &handle,
                "ectool",
                helper::to_vec_string(vec!["flashspiinfo"]),
                true,
            )
            .await
        }
        "EC Protocol Information" => {
            execute::execute_program(
                &handle,
                "ectool",
                helper::to_vec_string(vec!["protoinfo"]),
                true,
            )
            .await
        }
        "Temperature Sensor Information" => {
            execute::execute_program(
                &handle,
                "ectool",
                helper::to_vec_string(vec!["tempsinfo", "all"]),
                true,
            )
            .await
        }
        "Power Delivery Information" => {
            let pd = execute::execute_ectool_with_retry(
                &handle,
                helper::to_vec_string(vec!["usbpdpower"]),
                "pd",
            )
            .await;
            match pd {
                Ok(pd_out) => {
                    let c0 = execute::execute_program(
                        &handle,
                        "ectool",
                        helper::to_vec_string(vec!["typecstatus", "0"]),
                        true,
                    )
                    .await;
                    let c1 = execute::execute_program(
                        &handle,
                        "ectool",
                        helper::to_vec_string(vec!["typecstatus", "1"]),
                        true,
                    )
                    .await;
                    format!(
                        "=== USB PD Power ===\n{}\n\n=== Port C0 ===\n{}\n\n=== Port C1 ===\n{}",
                        pd_out.trim(),
                        c0.trim(),
                        c1.trim()
                    )
                }
                Err(_) => {
                    execute::execute_program(
                        &handle,
                        "ectool",
                        helper::to_vec_string(vec!["pdlog"]),
                        true,
                    )
                    .await
                }
            }
        }
        "cbi0" => {
            execute::execute_program(
                &handle,
                "ectool",
                helper::to_vec_string(vec!["cbi", "get", "0"]),
                true,
            )
            .await
        }
        "cbi1" => {
            execute::execute_program(
                &handle,
                "ectool",
                helper::to_vec_string(vec!["cbi", "get", "1"]),
                true,
            )
            .await
        }
        "cbi2" => {
            execute::execute_program(
                &handle,
                "ectool",
                helper::to_vec_string(vec!["cbi", "get", "2"]),
                true,
            )
            .await
        }
        "cbi3" => {
            execute::execute_program(
                &handle,
                "ectool",
                helper::to_vec_string(vec!["cbi", "get", "3"]),
                true,
            )
            .await
        }
        "cbi4" => {
            execute::execute_program(
                &handle,
                "ectool",
                helper::to_vec_string(vec!["cbi", "get", "4"]),
                true,
            )
            .await
        }
        "cbi5" => {
            execute::execute_program(
                &handle,
                "ectool",
                helper::to_vec_string(vec!["cbi", "get", "5"]),
                true,
            )
            .await
        }
        "cbi6" => {
            execute::execute_program(
                &handle,
                "ectool",
                helper::to_vec_string(vec!["cbi", "get", "6"]),
                true,
            )
            .await
        }
        "cbi7" => {
            execute::execute_program(
                &handle,
                "ectool",
                helper::to_vec_string(vec!["cbi", "get", "7"]),
                true,
            )
            .await
        }
        "cbi8" => {
            execute::execute_program(
                &handle,
                "ectool",
                helper::to_vec_string(vec!["cbi", "get", "8"]),
                true,
            )
            .await
        }
        "cbi9" => {
            execute::execute_program(
                &handle,
                "ectool",
                helper::to_vec_string(vec!["cbi", "get", "9"]),
                true,
            )
            .await
        }
        "cbi10" => {
            execute::execute_program(
                &handle,
                "ectool",
                helper::to_vec_string(vec!["cbi", "get", "10"]),
                true,
            )
            .await
        }
        _ => "Select An Option".to_string(),
    };
    let cleaned: String = output
        .lines()
        .filter(|line| !line.trim().is_empty()) // Keep non-empty lines
        .collect::<Vec<_>>()
        .join("\n");
    cleaned
}

#[tauri::command]
fn copy(handle: tauri::AppHandle, text: String) {
    handle.clipboard().write_text(text).unwrap();
}

#[tauri::command]
fn save(app: tauri::AppHandle, filename: String, content: String) {
    save_to_files::select_path(app, filename, content);
}

#[tauri::command]
fn local_storage(function: &str, option: &str, value: &str) -> String {
    save_to_local::local_storage(function, option, value)
}

#[tauri::command]
fn log_event(app: AppHandle, level: String, category: String, message: String) {
    app_log::log_entry(Some(&app), &level, &category, &message);
}

#[tauri::command]
fn clear_app_log(app: AppHandle) -> Result<String, String> {
    app_log::clear(&app)
}

#[tauri::command]
async fn get_temps(handle: tauri::AppHandle) -> Option<u16> {
    let temps = execute::execute_ectool_temps(&handle).await.ok()?;
    let sensors = local_storage("get", "sensor_selection", "");
    let selected = local_storage("get", "fan_temp_sensor", "");
    temps::get_temp(&temps, &sensors, &selected)
}

#[tauri::command]
#[cfg_attr(windows, allow(unused_variables))]
fn boardname(handle: tauri::AppHandle) -> String {
    #[cfg(windows)]
    {
        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);

        hklm.open_subkey("HARDWARE\\DESCRIPTION\\System\\BIOS")
            .and_then(|bios_key| bios_key.get_value::<String, _>("BaseBoardProduct"))
            .unwrap_or_else(|_| String::from("Unknown"))
    }
    #[cfg(target_os = "linux")]
    {
        execute::execute_relay(
            handle,
            "cat",
            vec!["/sys/class/dmi/id/product_name".to_string()],
            true,
        )
        .trim()
        .to_string()
    }

    #[cfg(target_os = "macos")]
    {
        String::from("unknown")
    }
}

#[tauri::command]
#[allow(unreachable_code)]
fn os() -> String {
    #[cfg(target_os = "windows")]
    {
        return String::from("windows");
    }
    #[cfg(target_os = "macos")]
    {
        return String::from("macOS");
    }
    #[cfg(target_os = "linux")]
    {
        return String::from("linux");
    }

    String::from("unknown")
}

#[tauri::command]
fn change_activity_light(selected: String) {
    activity_light::set_color(selected);
}

#[tauri::command]
fn autostart(app: AppHandle, value: bool) -> Result<(), String> {
    let autolaunch = app.autolaunch();
    let res = if value {
        autolaunch.enable()
    } else if autolaunch.is_enabled().unwrap_or(false) {
        autolaunch.disable()
    } else {
        Ok(())
    };
    if let Err(err) = res {
        app_log::error(
            Some(&app),
            "settings",
            &format!("Failed to update autostart={value}: {err}"),
        );
        return Err(err.to_string());
    }
    app_log::info(Some(&app), "settings", &format!("Autostart set to {value}"));
    Ok(())
}

#[tauri::command]
async fn get_fan_json() -> String {
    let output = local_storage("get", "profiles", "");
    let default_array = String::from("[{\"id\":0,\"name\":\"Default\",\"array\":[0,10,25,40,60,80,95,100,100,100,100,100,100],\"selected\":true,\"disabled\":true,\"class\":\"transparent\",\"img_class\":\"btn-outline-info\",\"img\":\"\\uF4CB\"},{\"id\":1,\"name\":\"Aggressive\",\"array\":[0,10,40,50,60,90,100,100,100,100,100,100,100],\"selected\":false,\"disabled\":true,\"class\":\"transparent\",\"img_class\":\"btn-outline-info\",\"img\":\"\\uF4CB\"},{\"id\":2,\"name\":\"Quiet\",\"array\":[0,15,20,30,40,55,90,100,100,100,100,100,100],\"selected\":false,\"disabled\":true,\"class\":\"transparent\",\"img_class\":\"btn-outline-info\",\"img\":\"\\uF4CB\"}]");
    if !output.contains("[") {
        default_array
    } else {
        output
    }
}

#[tauri::command]
async fn get_rgb_json() -> String {
    local_storage("get", "rgbprofiles", "")
}

#[tauri::command]
async fn set_fan_mode(
    handle: tauri::AppHandle,
    fan_cache: tauri::State<'_, FanDutyCache>,
    hys_state: tauri::State<'_, FanHysteresisState>,
    mode: &str,
) -> Result<(), String> {
    let arguments = match mode {
        "auto" => helper::to_vec_string(vec!["autofanctrl"]),
        "off" => helper::to_vec_string(vec!["fanduty", "0"]),
        "max" => helper::to_vec_string(vec!["fanduty", "100"]),
        _ => return Err("Invalid fan mode".to_string()),
    };
    if let Ok(mut guard) = fan_cache.0.lock() {
        *guard = None;
    }
    if let Ok(mut guard) = hys_state.0.lock() {
        *guard = None;
    }
    execute::execute_fan(&handle, arguments).await?;
    app_log::info(Some(&handle), "fan", &format!("Fan mode set to {mode}"));
    Ok(())
}

#[tauri::command]
async fn set_custom_fan(
    handle: tauri::AppHandle,
    fan_cache: tauri::State<'_, FanDutyCache>,
    hys_state: tauri::State<'_, FanHysteresisState>,
    temp: u16,
    array: Vec<u8>,
    force: Option<bool>,
) -> Result<u8, String> {
    let force_send = force.unwrap_or(false);
    let hysteresis = local_storage("get", "fan_hysteresis_c", "")
        .trim()
        .parse::<u16>()
        .unwrap_or(2)
        .min(5);
    let prev_effective = if force_send {
        None
    } else {
        hys_state.0.lock().ok().and_then(|guard| *guard)
    };
    let effective_temp = custom_fan::apply_hysteresis(prev_effective, temp, hysteresis);
    let duty = custom_fan::calculate_fan_percentage(effective_temp, &array)?;
    let now = SystemTime::now();
    let last = fan_cache.0.lock().ok().and_then(|guard| *guard);
    if !custom_fan::should_send_fan_duty(
        last,
        duty,
        force_send,
        now,
        custom_fan::FAN_DUTY_KEEPALIVE,
    ) {
        if let Ok(mut guard) = hys_state.0.lock() {
            *guard = Some(effective_temp);
        }
        return Ok(duty);
    }
    let fan_speed = duty.to_string();
    execute::execute_fan(&handle, helper::to_vec_string(vec!["fanduty", &fan_speed])).await?;
    if let Ok(mut guard) = fan_cache.0.lock() {
        *guard = Some((duty, SystemTime::now()));
    }
    if let Ok(mut guard) = hys_state.0.lock() {
        *guard = Some(effective_temp);
    }
    Ok(duty)
}

#[tauri::command]
async fn get_dashboard_telemetry(
    handle: tauri::AppHandle,
    include_power: Option<bool>,
) -> hardware::DashboardTelemetry {
    let temps_res = execute::execute_ectool_temps(&handle).await;
    let temps_ok = temps_res.is_ok();
    let temps_out = temps_res.unwrap_or_default();
    let parsed_sensors = temps::parse_ec_temps(&temps_out);
    let sensors = parsed_sensors
        .into_iter()
        .map(|(name, temp_c)| hardware::SensorReading { name, temp_c })
        .collect::<Vec<_>>();
    let selection = local_storage("get", "sensor_selection", "");
    let selected_sensor = local_storage("get", "fan_temp_sensor", "");
    let active_temp = temps::get_temp(&temps_out, &selection, &selected_sensor);

    let rpm_res = execute::execute_ectool_with_retry(
        &handle,
        helper::to_vec_string(vec!["pwmgetfanrpm", "all"]),
        "fan",
    )
    .await;
    let ec_connected = temps_ok || rpm_res.is_ok();
    let rpm_out = rpm_res.unwrap_or_default();
    let (fan_exists, fan_rpm) = hardware::parse_fan_zero_rpm(&rpm_out);

    let (
        ac_present,
        battery_soc,
        battery_state,
        charge_mode,
        sustainer_upper,
        battery_power_watts,
    ) = if include_power.unwrap_or(false) {
        let cs_out = execute::execute_ectool_with_retry(
            &handle,
            helper::to_vec_string(vec!["chargestate", "show"]),
            "power",
        )
        .await
        .unwrap_or_default();
        let batt_out = execute::execute_ectool_with_retry(
            &handle,
            helper::to_vec_string(vec!["battery"]),
            "power",
        )
        .await
        .unwrap_or_default();
        let cc_out = execute::execute_ectool_with_retry(
            &handle,
            helper::to_vec_string(vec!["chargecontrol"]),
            "power",
        )
        .await
        .unwrap_or_default();
        let info = hardware::parse_battery_info(&batt_out, &cs_out, &cc_out);
        (
            info.ac_present,
            info.soc_percent,
            info.battery_state,
            info.charge_mode,
            info.sustainer_upper,
            info.power_watts,
        )
    } else {
        (None, None, String::new(), String::new(), None, None)
    };

    hardware::DashboardTelemetry {
        ec_connected,
        sensors,
        active_temp,
        fan_rpm,
        fan_exists,
        ac_present,
        battery_soc,
        battery_state,
        charge_mode,
        sustainer_upper,
        battery_power_watts,
    }
}

#[tauri::command]
async fn get_battery_info(handle: tauri::AppHandle) -> Result<hardware::BatteryInfo, String> {
    let battery_res = execute::execute_ectool_with_retry(
        &handle,
        helper::to_vec_string(vec!["battery"]),
        "battery",
    )
    .await;
    let chargestate_res = execute::execute_ectool_with_retry(
        &handle,
        helper::to_vec_string(vec!["chargestate", "show"]),
        "battery",
    )
    .await;
    let chargecontrol_res = execute::execute_battery(
        &handle,
        helper::to_vec_string(vec!["chargecontrol"]),
    )
    .await;
    if battery_res.is_err() && chargestate_res.is_err() && chargecontrol_res.is_err() {
        return Err(battery_res
            .err()
            .or_else(|| chargestate_res.err())
            .or_else(|| chargecontrol_res.err())
            .unwrap_or_else(|| "Failed to read battery info".to_string()));
    }
    let battery_out = battery_res.unwrap_or_default();
    let chargestate_out = chargestate_res.unwrap_or_default();
    let chargecontrol_out = chargecontrol_res.unwrap_or_default();
    Ok(hardware::parse_battery_info(
        &battery_out,
        &chargestate_out,
        &chargecontrol_out,
    ))
}

#[tauri::command]
async fn set_charge_override(handle: tauri::AppHandle, port: String) -> Result<String, String> {
    let normalized = port.trim().to_ascii_lowercase();
    if !matches!(normalized.as_str(), "off" | "0" | "1") {
        return Err("Invalid charge override port".to_string());
    }
    let output = execute::execute_battery(
        &handle,
        vec!["chargeoverride".to_string(), normalized.clone()],
    )
    .await?;
    app_log::info(
        Some(&handle),
        "power",
        &format!("Charge override set to {normalized}"),
    );
    Ok(output)
}

#[tauri::command]
async fn get_usb_pd_info(handle: tauri::AppHandle) -> Result<Vec<hardware::UsbPdPortInfo>, String> {
    let usbpdpower_out = execute::execute_ectool_with_retry(
        &handle,
        helper::to_vec_string(vec!["usbpdpower"]),
        "pd",
    )
    .await?;
    let c0_out = execute::execute_ectool_with_retry(
        &handle,
        helper::to_vec_string(vec!["typecstatus", "0"]),
        "pd",
    )
    .await
    .unwrap_or_default();
    let c1_out = execute::execute_ectool_with_retry(
        &handle,
        helper::to_vec_string(vec!["typecstatus", "1"]),
        "pd",
    )
    .await
    .unwrap_or_default();
    Ok(hardware::parse_usb_pd_ports(&usbpdpower_out, &c0_out, &c1_out))
}

async fn read_kb_backlight(handle: &tauri::AppHandle) -> hardware::KbBacklightInfo {
    let out = execute::execute_ectool_with_retry(
        handle,
        helper::to_vec_string(vec!["pwmgetkblight"]),
        "keyboard",
    )
    .await
    .unwrap_or_default();
    let kb = hardware::parse_kb_backlight(&out);
    if kb.supported && kb.percent > 0 {
        KB_BACKLIGHT_MODE.store(KB_MODE_NATIVE, Ordering::Relaxed);
        return kb;
    }
    if KB_BACKLIGHT_MODE.load(Ordering::Relaxed) == KB_MODE_RAW_PWM || kb.supported {
        if let Ok(duty_out) = execute::execute_ectool_with_retry(
            handle,
            helper::to_vec_string(vec!["pwmgetduty", "kb"]),
            "keyboard",
        )
        .await
        {
            if let Some(duty) = hardware::parse_pwm_duty(&duty_out) {
                if duty > 0 {
                    KB_BACKLIGHT_MODE.store(KB_MODE_RAW_PWM, Ordering::Relaxed);
                }
                return hardware::KbBacklightInfo {
                    supported: true,
                    percent: hardware::pwm_duty_to_percent(duty as u32),
                };
            }
        }
    }
    kb
}

#[tauri::command]
async fn get_kb_backlight(handle: tauri::AppHandle) -> hardware::KbBacklightInfo {
    read_kb_backlight(&handle).await
}

#[tauri::command]
async fn set_kb_backlight(handle: tauri::AppHandle, percent: u8) -> Result<u8, String> {
    if percent > 100 {
        return Err("Keyboard backlight must be 0–100%".to_string());
    }
    if KB_BACKLIGHT_MODE.load(Ordering::Relaxed) == KB_MODE_RAW_PWM {
        let duty = hardware::percent_to_pwm_duty(percent);
        execute::execute_ectool_with_retry(
            &handle,
            vec!["pwmsetduty".to_string(), "kb".to_string(), duty.to_string()],
            "keyboard",
        )
        .await?;
        app_log::info(
            Some(&handle),
            "keyboard",
            &format!("Keyboard backlight set to {percent}% (PWM duty={duty})"),
        );
        return Ok(percent);
    }

    execute::execute_ectool_with_retry(
        &handle,
        vec!["pwmsetkblight".to_string(), percent.to_string()],
        "keyboard",
    )
    .await?;
    if percent > 0 && KB_BACKLIGHT_MODE.load(Ordering::Relaxed) == KB_MODE_UNKNOWN {
        let verify_out = execute::execute_ectool_with_retry(
            &handle,
            helper::to_vec_string(vec!["pwmgetkblight"]),
            "keyboard",
        )
        .await
        .unwrap_or_default();
        let verify = hardware::parse_kb_backlight(&verify_out);
        if verify.supported && verify.percent == 0 {
            let duty = hardware::percent_to_pwm_duty(percent);
            execute::execute_ectool_with_retry(
                &handle,
                vec!["pwmsetduty".to_string(), "kb".to_string(), duty.to_string()],
                "keyboard",
            )
            .await?;
            KB_BACKLIGHT_MODE.store(KB_MODE_RAW_PWM, Ordering::Relaxed);
            app_log::warn(
                Some(&handle),
                "keyboard",
                &format!(
                    "EC reported keyboard backlight disabled after pwmsetkblight {percent}% (RO->RW sysjump bug); switched to direct PWM fallback (pwmsetduty kb)"
                ),
            );
            app_log::info(
                Some(&handle),
                "keyboard",
                &format!("Keyboard backlight set to {percent}% (PWM duty={duty})"),
            );
            return Ok(percent);
        } else if verify.supported && verify.percent > 0 {
            KB_BACKLIGHT_MODE.store(KB_MODE_NATIVE, Ordering::Relaxed);
        }
    }
    app_log::info(
        Some(&handle),
        "keyboard",
        &format!("Keyboard backlight set to {percent}%"),
    );
    Ok(percent)
}

#[tauri::command]
async fn set_chassis_led(
    handle: tauri::AppHandle,
    name: String,
    mode: String,
) -> Result<(), String> {
    let name_l = name.trim().to_ascii_lowercase();
    let mode_l = mode.trim().to_ascii_lowercase();
    if !matches!(name_l.as_str(), "power" | "left" | "right") {
        return Err("Invalid LED name".to_string());
    }
    if !matches!(mode_l.as_str(), "auto" | "off" | "white" | "amber") {
        return Err("Invalid LED mode".to_string());
    }
    if name_l == "power" && mode_l == "amber" {
        return Err("Amber mode is not supported on power LED".to_string());
    }
    execute::execute_ectool_with_retry(
        &handle,
        vec!["led".to_string(), name_l.clone(), mode_l.clone()],
        "led",
    )
    .await?;
    app_log::info(
        Some(&handle),
        "led",
        &format!("Chassis LED \"{name_l}\" set to {mode_l}"),
    );
    Ok(())
}

#[tauri::command]
async fn set_all_chassis_leds(handle: tauri::AppHandle, mode: String) -> Result<(), String> {
    let mode_l = mode.trim().to_ascii_lowercase();
    if !matches!(mode_l.as_str(), "auto" | "off") {
        return Err("Invalid LED night mode".to_string());
    }
    let mut succeeded = 0usize;
    let mut last_err = String::new();
    for name in ["power", "left", "right"] {
        match execute::execute_ectool_with_retry(
            &handle,
            vec!["led".to_string(), name.to_string(), mode_l.clone()],
            "led",
        )
        .await
        {
            Ok(_) => succeeded += 1,
            Err(err) => {
                app_log::warn(
                    Some(&handle),
                    "led",
                    &format!("Skipped LED \"{name}\" for mode {mode_l}: {err}"),
                );
                last_err = err;
            }
        }
    }
    if succeeded == 0 {
        return Err(if last_err.is_empty() {
            "No supported chassis LEDs found".to_string()
        } else {
            last_err
        });
    }
    let _ = local_storage(
        "save",
        "chassis_led_night_mode",
        if mode_l == "off" { "true" } else { "false" },
    );
    app_log::info(
        Some(&handle),
        "led",
        &format!("All chassis LEDs set to {mode_l} ({succeeded}/3)"),
    );
    Ok(())
}

#[tauri::command]
async fn get_hardware_extras(handle: tauri::AppHandle) -> hardware::HardwareExtras {
    let kb_backlight = read_kb_backlight(&handle).await;

    let mut leds = Vec::new();
    for name in ["power", "left", "right"] {
        let out = execute::execute_ectool_with_retry(
            &handle,
            vec!["led".to_string(), name.to_string(), "query".to_string()],
            "led",
        )
        .await
        .unwrap_or_default();
        leds.push(hardware::parse_led_query(name, &out));
    }

    let pchg_out = execute::execute_ectool_with_retry(
        &handle,
        helper::to_vec_string(vec!["pchg", "0"]),
        "hardware",
    )
    .await
    .unwrap_or_default();
    let stylus_charger = hardware::parse_stylus_charger(&pchg_out);

    let switches_out = execute::execute_ectool_with_retry(
        &handle,
        helper::to_vec_string(vec!["mkbpget", "switches"]),
        "switches",
    )
    .await
    .unwrap_or_default();
    let angle_out = execute::execute_ectool_with_retry(
        &handle,
        helper::to_vec_string(vec!["motionsense", "tablet_mode_angle"]),
        "switches",
    )
    .await
    .unwrap_or_default();
    let switches = hardware::parse_switches_info(&switches_out, &angle_out);

    hardware::HardwareExtras {
        kb_backlight,
        leds,
        stylus_charger,
        switches,
    }
}

#[tauri::command]
async fn set_tablet_mode_angle(
    handle: tauri::AppHandle,
    angle: u16,
    hysteresis: u16,
) -> Result<String, String> {
    if !(100..=360).contains(&angle) {
        return Err("Tablet mode angle must be between 100 and 360 degrees".to_string());
    }
    if hysteresis > 45 {
        return Err("Tablet mode hysteresis must be between 0 and 45 degrees".to_string());
    }
    let out = execute::execute_ectool_with_retry(
        &handle,
        vec![
            "motionsense".to_string(),
            "tablet_mode_angle".to_string(),
            angle.to_string(),
            hysteresis.to_string(),
        ],
        "switches",
    )
    .await?;
    app_log::info(
        Some(&handle),
        "switches",
        &format!("Tablet mode angle set to {angle} (hysteresis={hysteresis})"),
    );
    Ok(out)
}

fn get_battery_arguments(action: &str, value: &str) -> Result<Vec<String>, String> {
    match action {
        "status" => Ok(vec!["chargecontrol".to_string()]),
        "limit" => {
            let upper = value.parse::<u8>().map_err(|_| "Charge limit must be 5–100%".to_string())?;
            if !(5..=100).contains(&upper) {
                return Err("Charge limit must be 5–100%".to_string());
            }
            Ok(vec!["chargecontrol".to_string(), "normal".to_string(), (upper - 5).to_string(), upper.to_string()])
        }
        "disable_limit" => Ok(vec!["chargecontrol".to_string(), "normal".to_string()]),
        "mode" => {
            if !matches!(value, "normal" | "idle" | "discharge") {
                return Err("Invalid battery mode".to_string());
            }
            Ok(vec!["chargecontrol".to_string(), value.to_string()])
        }
        "current" => {
            let current = value.parse::<u32>().map_err(|_| "Current limit must be a positive integer (mA)".to_string())?;
            if current == 0 {
                return Err("Current limit must be a positive integer (mA)".to_string());
            }
            Ok(vec!["chargecurrentlimit".to_string(), current.to_string()])
        }
        _ => Err("Invalid battery action".to_string()),
    }
}

fn verify_battery_status(action: &str, value: &str, status: &str) -> Result<(), String> {
    let status_lower = status.to_ascii_lowercase();
    let verified = match action {
        "limit" => {
            let upper = value.parse::<u8>().map_err(|_| "Invalid charge limit".to_string())?;
            status_lower.lines().any(|line| {
                let compact: String = line.split_whitespace().collect();
                compact.starts_with("batterysustainer=on(")
                    && compact.contains(&format!("({}%~{}%)", upper - 5, upper))
            })
        }
        "mode" => status_lower.lines().any(|line| {
            line.contains("charge mode")
                && line.split('=').nth(1).is_some_and(|mode| mode.trim_start().starts_with(value))
        }),
        "disable_limit" => status_lower.lines().any(|line| {
            let compact: String = line.split_whitespace().collect();
            compact.starts_with("batterysustainer=off")
        }),
        _ => true,
    };
    if verified {
        Ok(())
    } else {
        Err(format!("EC status did not confirm the requested setting:\n{status}"))
    }
}

#[tauri::command]
async fn battery_control(handle: tauri::AppHandle, action: String, value: String) -> Result<String, String> {
    let arguments = get_battery_arguments(&action, &value)?;
    let output = execute::execute_battery(&handle, arguments).await?;
    if matches!(action.as_str(), "limit" | "disable_limit" | "mode") {
        let settle_ms = if action == "limit" { 350 } else { 150 };
        let _ = tauri::async_runtime::spawn_blocking(move || {
            std::thread::sleep(std::time::Duration::from_millis(settle_ms));
        })
        .await;
        let status = execute::execute_battery(&handle, vec!["chargecontrol".to_string()]).await?;
        if let Err(error) = verify_battery_status(&action, &value, &status) {
            app_log::error(
                Some(&handle),
                "battery",
                &format!("action={action} value=\"{value}\" verification failed: {error}"),
            );
            return Err(error);
        }
        app_log::info(
            Some(&handle),
            "battery",
            &format!("action={action} value=\"{value}\" confirmed: {status}"),
        );
        Ok(status)
    } else if action == "status" {
        Ok(output)
    } else {
        app_log::info(
            Some(&handle),
            "battery",
            &format!("action={action} value=\"{value}\" command accepted"),
        );
        Ok(String::new())
    }
}

#[cfg(test)]
mod battery_tests {
    use super::{get_battery_arguments, verify_battery_status};

    #[test]
    fn builds_validated_charge_commands() {
        assert_eq!(get_battery_arguments("limit", "80"), Ok(vec!["chargecontrol".into(), "normal".into(), "75".into(), "80".into()]));
        assert_eq!(get_battery_arguments("disable_limit", ""), Ok(vec!["chargecontrol".into(), "normal".into()]));
        assert_eq!(get_battery_arguments("mode", "idle"), Ok(vec!["chargecontrol".into(), "idle".into()]));
        assert_eq!(get_battery_arguments("mode", "discharge"), Ok(vec!["chargecontrol".into(), "discharge".into()]));
        assert_eq!(get_battery_arguments("current", "1000"), Ok(vec!["chargecurrentlimit".into(), "1000".into()]));
        assert!(get_battery_arguments("limit", "4").is_err());
        assert!(get_battery_arguments("mode", "normal idle").is_err());
        assert!(get_battery_arguments("current", "0").is_err());
    }

    #[test]
    fn refuses_to_claim_unconfirmed_charging_settings() {
        let off = "charge mode = NORMAL(0)\nBattery sustainer = off (-1% ~ -1%)";
        let on = "charge mode = NORMAL(0)\nBattery sustainer = on (75% ~ 80%)";
        assert!(verify_battery_status("limit", "80", off).is_err());
        assert!(verify_battery_status("disable_limit", "", off).is_ok());
        assert!(verify_battery_status("disable_limit", "", on).is_err());
        assert!(verify_battery_status("limit", "80", on).is_ok());
        assert!(verify_battery_status("limit", "90", on).is_err());
        assert!(verify_battery_status("limit", "80", "Battery sustainer = on (70% ~ 80%)").is_err());
        assert!(verify_battery_status("limit", "5", "Battery sustainer = on (50% ~ 55%)").is_err());
        assert!(verify_battery_status("mode", "idle", off).is_err());
        assert!(verify_battery_status("mode", "normal", off).is_ok());
        assert!(verify_battery_status("mode", "discharge", "charge mode = DISCHARGE(2)").is_ok());
    }
}

#[tauri::command]
async fn transfer_fan_curves(
    app: AppHandle,
    window: tauri::WebviewWindow,
    fan_cache: tauri::State<'_, FanDutyCache>,
    hys_state: tauri::State<'_, FanHysteresisState>,
    name: String,
    array: Vec<u8>,
) -> Result<u8, String> {
    if !matches!(window.label(), "main" | "Custom_Fans") {
        return Err("Invalid fan curve window".to_string());
    }
    custom_fan::calculate_fan_percentage(85, &array)?;
    let mut profiles: Vec<serde_json::Value> = serde_json::from_str(&get_fan_json().await)
        .map_err(|error| format!("Unable to load fan profiles: {error}"))?;
    let mut found = false;
    for profile in &mut profiles {
        let selected = profile.get("name").and_then(|value| value.as_str()) == Some(name.as_str());
        if selected {
            found = true;
            profile["array"] = serde_json::json!(array);
        }
        profile["selected"] = serde_json::Value::Bool(selected);
    }
    if !found {
        return Err("Selected fan profile was not found".to_string());
    }
    let saved = serde_json::to_string(&profiles).map_err(|error| error.to_string())?;
    let main = app.get_webview_window("main").ok_or("Main window is unavailable")?;
    let output = execute::execute_ectool_temps(&app).await?;
    let selection = local_storage("get", "sensor_selection", "");
    let sensor = local_storage("get", "fan_temp_sensor", "");
    let temp = temps::get_temp(&output, &selection, &sensor).ok_or_else(|| {
        let message = "Temperature sensor is unavailable".to_string();
        app_log::error(
            Some(&app),
            "fan",
            &format!("Failed to apply custom fan curve \"{name}\": {message}"),
        );
        message
    })?;
    let duty = custom_fan::calculate_fan_percentage(temp, &array).map_err(|error| {
        app_log::error(
            Some(&app),
            "fan",
            &format!("Failed to calculate custom fan curve \"{name}\": {error}"),
        );
        error
    })?;
    let speed = duty.to_string();
    if let Ok(mut guard) = fan_cache.0.lock() {
        *guard = None;
    }
    if let Ok(mut guard) = hys_state.0.lock() {
        *guard = None;
    }
    execute::execute_fan(&app, helper::to_vec_string(vec!["fanduty", &speed])).await?;
    if let Ok(mut guard) = fan_cache.0.lock() {
        *guard = Some((duty, SystemTime::now()));
    }
    if let Ok(mut guard) = hys_state.0.lock() {
        *guard = Some(temp);
    }
    local_storage("save", "profiles", &saved);
    if local_storage("get", "profiles", "") != saved {
        return Err("Unable to save selected fan profile".to_string());
    }

    app.emit_to(
        EventTarget::webview_window("main"),
        "fan_curve",
        serde_json::json!({"name": name, "array": array, "temp": temp, "duty": duty}),
    ).map_err(|error| error.to_string())?;
    main.show().map_err(|error| error.to_string())?;
    main.set_focus().map_err(|error| error.to_string())?;
    app_log::info(
        Some(&app),
        "fan",
        &format!("Applied custom fan curve profile=\"{name}\" temp={temp}C duty={speed}%"),
    );
    Ok(duty)
}

#[tauri::command]
fn transfer_rgb(app: AppHandle, rgb: String) {
    println!("{}", &rgb);
    app.emit_to(EventTarget::webview_window("main"), "rgb", &rgb)
        .expect("failure to transmit data");
}

#[tauri::command]
fn setzoom(handle: tauri::AppHandle, scale: f64) {
    let windows = handle.webview_windows();
    for (_, window) in windows.iter() {
        let _ = window.set_zoom(scale);
    }
}

#[tauri::command]
fn reset(handle: tauri::AppHandle, state: tauri::State<'_, AppLanguage>) {
    app_log::warn(Some(&handle), "app", "Resetting application settings and restarting");
    let _ = local_storage("remove", "fan_boot", "");
    let _ = local_storage("remove", "start_app_tray", "");
    let _ = local_storage("remove", "sensor_selection", "");
    let _ = local_storage("remove", "fan_temp_sensor", "");
    let _ = local_storage("remove", "app_tray", "");
    let _ = local_storage("remove", "zoom", "");
    let _ = local_storage("remove", "profiles", "");
    let _ = local_storage("remove", "app_boot", "");
    let _ = local_storage("remove", "rgb", "");
    let _ = local_storage("remove", "language", "");
    let _ = local_storage("remove", "theme", "");
    let _ = local_storage("remove", "fan_hysteresis_c", "");
    let _ = local_storage("remove", "ac_dc_auto_switch", "");
    let _ = local_storage("remove", "ac_fan_profile", "");
    let _ = local_storage("remove", "dc_fan_profile", "");
    let _ = local_storage("remove", "kb_backlight_remember", "");
    let _ = local_storage("remove", "kb_backlight_saved", "");
    let _ = local_storage("remove", "kb_backlight_ac_dc_sync", "");
    let _ = local_storage("remove", "kb_backlight_ac", "");
    let _ = local_storage("remove", "kb_backlight_dc", "");
    let _ = local_storage("remove", "chassis_led_night_mode", "");
    if let Ok(mut language) = state.0.lock() {
        *language = "en".to_string();
    }
    let _ = autostart(handle.clone(), false);

    handle.restart();
}
#[tauri::command]
fn get_remap_json(hard_reset: bool) -> String {
    keyboard_remap::read_config(hard_reset)
}

#[tauri::command]
async fn set_remap(handle: tauri::AppHandle, params: String) -> Result<(), String> {
    #[cfg(not(windows))]
    {
        let _ = (handle, params);
        return Err("UNSUPPORTED_PLATFORM".into());
    }
    #[cfg(windows)]
    {
        let buffer = keyboard_remap::generate_config_from_json(&params)
            .map_err(|error| format!("INVALID_CONFIG: {error}"))?;
        keyboard_remap::validate_config(&buffer)
            .map_err(|error| format!("INVALID_CONFIG: {error}"))?;
        keyboard_remap::create_backup()
            .map_err(|error| format!("BACKUP_FAILED: {error}"))?;
        keyboard_remap::write_config(&buffer)
            .map_err(|error| format!("WRITE_FAILED: {error}"))?;
        execute::execute(&handle, "C:\\Program Files\\crosec\\croskbreload", Vec::new(), true)
            .await
            .map_err(|error| format!("RELOAD_FAILED: {error}"))?;
        Ok(())
    }
}

#[tauri::command]
fn reset_remap() -> bool {
    true
}

fn show_app_windows(app: &AppHandle) {
    let windows = app.webview_windows();
    for (_, window) in windows.iter() {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn main() {
    let initial_language = normalize_language(&local_storage("get", "language", ""));
    tauri::Builder::default()
        .plugin(tauri_plugin_process::init())
        .manage(AppLanguage(Mutex::new(initial_language.clone())))
        .manage(FanDutyCache(Mutex::new(None)))
        .manage(FanHysteresisState(Mutex::new(None)))
        .setup(move |app| {
            app_log::init(app.handle());
            let saved_theme = local_storage("get", "theme", "dark");
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_theme(resolve_tauri_theme(&saved_theme));
            }
            //to hide app if user wants it hidden upon boot
            let start_app_in_tray = local_storage("get", "start_app_tray", " ");
            if start_app_in_tray == "true" {
                let window = app.get_webview_window("main").unwrap();
                window.hide().unwrap();
            }

            let menu = build_tray_menu(app.handle(), &initial_language).unwrap();
            let _ = TrayIconBuilder::with_id("main-tray")
                .icon(app.default_window_icon().unwrap().clone())
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::DoubleClick {
                        button: MouseButton::Left,
                        ..
                    } = event
                    {
                        show_app_windows(tray.app_handle());
                    }
                })
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "fan_auto" => {
                        let _ = app.emit_to(EventTarget::webview_window("main"), "tray-fan-action", "auto");
                    }
                    "fan_off" => {
                        let _ = app.emit_to(EventTarget::webview_window("main"), "tray-fan-action", "off");
                    }
                    "fan_max" => {
                        let _ = app.emit_to(EventTarget::webview_window("main"), "tray-fan-action", "max");
                    }
                    "fan_quiet" => {
                        let _ = app.emit_to(EventTarget::webview_window("main"), "tray-fan-action", "profile:Quiet");
                    }
                    "fan_default" => {
                        let _ = app.emit_to(EventTarget::webview_window("main"), "tray-fan-action", "profile:Default");
                    }
                    "fan_aggressive" => {
                        let _ = app.emit_to(EventTarget::webview_window("main"), "tray-fan-action", "profile:Aggressive");
                    }
                    "quit" => app.exit(0),
                    "hide" => {
                        let window = app.webview_windows();
                        for (_, window) in window.iter() {
                            let _ = window.hide();
                        }
                    }
                    "show" => show_app_windows(app),
                    _ => {}
                })
                .tooltip(window_title(&initial_language, "main"))
                .build(app);
            let _ = update_native_language(app.handle(), &initial_language);
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let close_app_to_tray = local_storage("get", "app_tray", " ");
                if window.label() == "main" {
                    let windows = window.webview_windows();
                    if close_app_to_tray == "true" {
                        for (window_name, win) in windows.iter() {
                            if window_name == "main" {
                                let _ = win.hide();
                            } else {
                                let _ = win.close();
                            }
                        }
                        api.prevent_close();
                    } else {
                        for (window_name, win) in windows.iter() {
                            if window_name != "main" {
                                let _ = win.close();
                            }
                        }
                    }
                }
            }
        })
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--auto"]),
        ))
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_shell::init())
        .invoke_handler(tauri::generate_handler![
            open_window,
            execute,
            get_sensors,
            diagnostics,
            copy,
            save,
            local_storage,
            log_event,
            clear_app_log,
            get_temps,
            boardname,
            os,
            change_activity_light,
            autostart,
            get_fan_json,
            get_rgb_json,
            set_custom_fan,
            set_fan_mode,
            battery_control,
            transfer_fan_curves,
            transfer_rgb,
            setzoom,
            reset,
            set_language,
            set_window_theme,
            update_tray_tooltip,
            get_dashboard_telemetry,
            get_battery_info,
            set_charge_override,
            get_usb_pd_info,
            get_kb_backlight,
            set_kb_backlight,
            set_chassis_led,
            set_all_chassis_leds,
            get_hardware_extras,
            set_tablet_mode_angle,
            get_remap_json,
            set_remap,
            reset_remap,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
