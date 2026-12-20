//execute shell commands
use crate::{app_log, temps};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;
use std::time::Duration;
use tauri::async_runtime::Mutex as AsyncMutex;
use tauri_plugin_shell::ShellExt;

static ECTOOL_LOCK: OnceLock<AsyncMutex<()>> = OnceLock::new();
static EXPECTED_TEMP_SENSORS: AtomicUsize = AtomicUsize::new(0);

fn ectool_lock() -> &'static AsyncMutex<()> {
    ECTOOL_LOCK.get_or_init(|| AsyncMutex::new(()))
}

//location of ectool excuteable
#[cfg(target_os = "linux")]
const ECTOOL: &str = "ectool";
#[cfg(windows)]
const ECTOOL: &str = "C:\\Program Files\\crosec\\ectool";
#[cfg(target_os = "macos")]
const ECTOOL: &str = "/usr/local/bin/ectool";

//location of cbmem excuteable
#[cfg(target_os = "linux")]
const CBMEM: &str = "cbmem";
#[cfg(windows)]
const CBMEM: &str = "C:\\Program Files\\crosec\\cbmem";
#[cfg(target_os = "macos")]
const CBMEM: &str = "echo";

//executeable to get system information
#[cfg(any(target_os = "linux", target_os = "macos"))]
const GETSYSINFO: &str = "cat";
#[cfg(windows)]
const GETSYSINFO: &str = "echo";

// croskbreload
const KEYBOARD: &str = "C:\\Program Files\\crosec\\croskbreload";

pub fn is_transient_ec_error(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    if lower.contains("unable to start")
        || lower.contains("invalid_command")
        || lower.contains("access_denied")
        || lower.contains("invalid_param")
    {
        return false;
    }
    lower.contains("errno 4d5")
        || lower.contains("0x4d5")
        || lower.contains("error_retry")
        || lower.contains("ec result 255")
        || lower.contains("ec_res_busy")
        || lower.contains("ec_res_in_progress")
        || lower.contains("ec_res_timeout")
        || lower.contains("timed out")
        || lower.contains("timeout")
}

pub fn has_ec_transport_error(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    is_transient_ec_error(message)
        || lower.contains("ioctl errno")
        || lower.contains("ec result")
}

pub fn is_only_transient_ec_stderr(stderr: &str) -> bool {
    let mut saw_line = false;
    for line in stderr.lines().map(str::trim).filter(|line| !line.is_empty()) {
        saw_line = true;
        if !is_transient_ec_error(line) {
            return false;
        }
    }
    saw_line
}

pub fn is_confirmed_ectool_stdout(arguments: &[String], stdout: &str) -> bool {
    let lower = stdout.to_ascii_lowercase();
    match arguments.first().map(|s| s.to_ascii_lowercase()).as_deref() {
        Some("fanduty") => lower.contains("duty cycle set"),
        Some("autofanctrl") => lower.contains("automatic fan control is now on"),
        Some("pwmgetfanrpm") => lower.contains("fan ") && lower.contains("rpm:"),
        Some("pwmsetkblight") => lower.contains("keyboard backlight set"),
        Some("pwmgetkblight") => {
            lower.contains("current keyboard backlight")
                || lower.contains("keyboard backlight disabled")
        }
        Some("pwmsetduty") => lower.contains("pwm set"),
        Some("pwmgetduty") => lower.contains("current pwm duty"),
        Some("battery") => {
            lower.contains("present voltage") && lower.contains("remaining capacity")
        }
        Some("chargestate") => {
            lower.contains("ac =") || lower.contains("batt_state_of_charge")
        }
        Some("chargecontrol") => {
            if arguments.len() == 1 {
                lower.contains("charge mode =")
            } else {
                true
            }
        }
        Some("chargeoverride") => lower.contains("override") || stdout.trim().is_empty(),
        Some("usbpdpower") => lower.contains("port "),
        Some("typecstatus") => {
            lower.contains("port ") || lower.contains("polarity") || lower.contains("role")
        }
        Some("led") => {
            if arguments
                .get(2)
                .map(|s| s.eq_ignore_ascii_case("query"))
                .unwrap_or(false)
            {
                lower.contains("brightness range") || lower.contains("supported")
            } else {
                stdout.trim().is_empty() || lower.contains("led")
            }
        }
        Some("pchg") => lower.contains("state"),
        Some("mkbpget") => lower.contains("switches") || lower.contains("0x"),
        Some("motionsense") => {
            lower.contains("lid_angle") || lower.contains("hys") || !stdout.trim().is_empty()
        }
        _ => false,
    }
}

pub fn merge_temp_sensor_lines(merged: &mut Vec<(String, String)>, stdout: &str) -> usize {
    let parsed = temps::parse_ec_temp_lines(stdout);
    let count = parsed.len();
    for (name, line) in parsed {
        if let Some((_, existing_line)) = merged.iter_mut().find(|(existing, _)| existing == &name)
        {
            *existing_line = line;
        } else {
            merged.push((name, line));
        }
    }
    count
}

fn format_merged_temp_lines(merged: &[(String, String)]) -> String {
    merged
        .iter()
        .map(|(_, line)| line.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn extract_ectool_error(
    status_success: bool,
    stdout: &str,
    stderr: &str,
    status_debug: &str,
) -> Option<String> {
    let stderr_trimmed = stderr.trim();
    let stdout_trimmed = stdout.trim();
    if !status_success {
        return Some(if !stderr_trimmed.is_empty() {
            stderr_trimmed.to_string()
        } else if !stdout_trimmed.is_empty() {
            stdout_trimmed.to_string()
        } else {
            format!("ectool exited with status {status_debug}")
        });
    }
    if !stderr_trimmed.is_empty() && has_ec_transport_error(stderr_trimmed) {
        return Some(stderr_trimmed.to_string());
    }
    None
}

pub async fn execute(
    app: &tauri::AppHandle,
    program: &str,
    arguments: Vec<String>,
    reply: bool,
) -> Result<String, String> {
    let args_joined = arguments.join(" ");
    let shell = app.shell();
    let _ec_guard = if program == ECTOOL {
        Some(ectool_lock().lock().await)
    } else {
        None
    };

    let output = shell.command(program).args(arguments).output().await;
    drop(_ec_guard);

    match output {
        Ok(out) => {
            let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            if out.status.success() {
                if program == ECTOOL {
                    if let Some(detail) = extract_ectool_error(
                        true,
                        &stdout,
                        &stderr,
                        &format!("{:?}", out.status),
                    ) {
                        app_log::warn(
                            Some(app),
                            "exec",
                            &format!(
                                "cmd=\"{program} {args_joined}\" status={:?} stderr=\"{detail}\"",
                                out.status
                            ),
                        );
                        if reply && stdout.trim().is_empty() {
                            return Err(detail);
                        }
                    }
                }
                if reply {
                    return Ok(stdout);
                }
            } else {
                let detail = if !stderr.is_empty() {
                    stderr
                } else if !stdout.trim().is_empty() {
                    stdout.trim().to_string()
                } else {
                    format!("Command exited with status {:?}", out.status)
                };
                app_log::error(
                    Some(app),
                    "exec",
                    &format!("cmd=\"{program} {args_joined}\" status={:?} detail=\"{detail}\"", out.status),
                );
                if reply {
                    return Err(detail);
                }
            }
        }
        Err(e) => {
            let err = format!("Shell command error: {e}");
            app_log::error(
                Some(app),
                "exec",
                &format!("cmd=\"{program} {args_joined}\" error=\"{err}\""),
            );
            if reply {
                return Err(err);
            }
        }
    }

    Ok(String::new())
}

pub async fn execute_ectool_with_retry(
    handle: &tauri::AppHandle,
    arguments: Vec<String>,
    category: &str,
) -> Result<String, String> {
    const RETRY_DELAYS_MS: [u64; 4] = [80, 150, 250, 400];
    let args_joined = arguments.join(" ");
    let total_attempts = RETRY_DELAYS_MS.len() + 1;

    for attempt in 1..=total_attempts {
        let output = {
            let _ec_guard = ectool_lock().lock().await;
            handle
                .shell()
                .command(ECTOOL)
                .args(arguments.clone())
                .output()
                .await
        };

        let err = match output {
            Ok(out) => {
                let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
                let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
                match extract_ectool_error(
                    out.status.success(),
                    &stdout,
                    &stderr,
                    &format!("{:?}", out.status),
                ) {
                    None => {
                        if attempt >= 3 {
                            app_log::info(
                                Some(handle),
                                category,
                                &format!("cmd=\"ectool {args_joined}\" succeeded on retry attempt {attempt}/{total_attempts}"),
                            );
                        }
                        return Ok(stdout);
                    }
                    Some(error) => {
                        if out.status.success()
                            && is_only_transient_ec_stderr(&stderr)
                            && is_confirmed_ectool_stdout(&arguments, &stdout)
                        {
                            if attempt >= 3 {
                                app_log::info(
                                    Some(handle),
                                    category,
                                    &format!("cmd=\"ectool {args_joined}\" confirmed on stdout despite transient stderr on attempt {attempt}/{total_attempts}"),
                                );
                            }
                            return Ok(stdout);
                        }
                        error
                    }
                }
            }
            Err(error) => format!("Unable to start ectool: {error}"),
        };

        if attempt <= RETRY_DELAYS_MS.len() && is_transient_ec_error(&err) {
            let delay_ms = RETRY_DELAYS_MS[attempt - 1];
            if attempt >= 3 {
                app_log::warn(
                    Some(handle),
                    category,
                    &format!("cmd=\"ectool {args_joined}\" attempt={attempt}/{total_attempts} transient_error=\"{err}\" retrying in {delay_ms}ms"),
                );
            }
            let _ = tauri::async_runtime::spawn_blocking(move || {
                std::thread::sleep(Duration::from_millis(delay_ms));
            })
            .await;
            continue;
        }

        app_log::error(
            Some(handle),
            category,
            &format!("cmd=\"ectool {args_joined}\" attempt={attempt}/{total_attempts} failed: {err}"),
        );
        return Err(err);
    }

    unreachable!("retry loop always returns on success or final attempt")
}

pub async fn execute_ectool_temps(handle: &tauri::AppHandle) -> Result<String, String> {
    const RETRY_DELAYS_MS: [u64; 4] = [80, 150, 250, 400];
    let arguments = vec!["temps".to_string(), "all".to_string()];
    let total_attempts = RETRY_DELAYS_MS.len() + 1;
    let mut merged: Vec<(String, String)> = Vec::new();
    let mut last_err = String::new();

    for attempt in 1..=total_attempts {
        let output = {
            let _ec_guard = ectool_lock().lock().await;
            handle
                .shell()
                .command(ECTOOL)
                .args(arguments.clone())
                .output()
                .await
        };

        match output {
            Ok(out) => {
                let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
                let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
                let parsed_count = merge_temp_sensor_lines(&mut merged, &stdout);
                let prev_expected = EXPECTED_TEMP_SENSORS.load(Ordering::Relaxed);
                EXPECTED_TEMP_SENSORS.fetch_max(merged.len(), Ordering::Relaxed);

                match extract_ectool_error(
                    out.status.success(),
                    &stdout,
                    &stderr,
                    &format!("{:?}", out.status),
                ) {
                    None => {
                        if attempt >= 3 {
                            app_log::info(
                                Some(handle),
                                "temps",
                                &format!("cmd=\"ectool temps all\" succeeded on retry attempt {attempt}/{total_attempts}"),
                            );
                        }
                        return Ok(if merged.len() > parsed_count {
                            format_merged_temp_lines(&merged)
                        } else {
                            stdout
                        });
                    }
                    Some(err) => {
                        if out.status.success() && is_only_transient_ec_stderr(&stderr) {
                            if prev_expected > 0 && merged.len() >= prev_expected {
                                return Ok(format_merged_temp_lines(&merged));
                            }
                            if prev_expected == 0 && parsed_count > 0 && attempt >= 2 {
                                return Ok(format_merged_temp_lines(&merged));
                            }
                            last_err = stderr.trim().to_string();
                            if attempt <= RETRY_DELAYS_MS.len() {
                                let delay_ms = RETRY_DELAYS_MS[attempt - 1];
                                if attempt >= 3 {
                                    app_log::warn(
                                        Some(handle),
                                        "temps",
                                        &format!("cmd=\"ectool temps all\" attempt={attempt}/{total_attempts} partial={}/{prev_expected} transient_error=\"{last_err}\" retrying in {delay_ms}ms", merged.len()),
                                    );
                                }
                                let _ = tauri::async_runtime::spawn_blocking(move || {
                                    std::thread::sleep(Duration::from_millis(delay_ms));
                                })
                                .await;
                                continue;
                            }
                        } else if attempt <= RETRY_DELAYS_MS.len() && is_transient_ec_error(&err) {
                            last_err = err;
                            let delay_ms = RETRY_DELAYS_MS[attempt - 1];
                            if attempt >= 3 {
                                app_log::warn(
                                    Some(handle),
                                    "temps",
                                    &format!("cmd=\"ectool temps all\" attempt={attempt}/{total_attempts} transient_error=\"{last_err}\" retrying in {delay_ms}ms"),
                                );
                            }
                            let _ = tauri::async_runtime::spawn_blocking(move || {
                                std::thread::sleep(Duration::from_millis(delay_ms));
                            })
                            .await;
                            continue;
                        } else {
                            last_err = err;
                            break;
                        }
                    }
                }
            }
            Err(error) => {
                last_err = format!("Unable to start ectool: {error}");
                break;
            }
        }
    }

    if !merged.is_empty() {
        let expected = EXPECTED_TEMP_SENSORS.load(Ordering::Relaxed);
        if merged.len() < expected {
            app_log::warn(
                Some(handle),
                "temps",
                &format!("cmd=\"ectool temps all\" returned partial sensor readings ({}/{expected}) due to transient EC error", merged.len()),
            );
        }
        return Ok(format_merged_temp_lines(&merged));
    }

    if last_err.is_empty() {
        last_err = "Failed to read temperatures".to_string();
    }
    app_log::error(
        Some(handle),
        "temps",
        &format!("cmd=\"ectool temps all\" attempt={total_attempts}/{total_attempts} failed: {last_err}"),
    );
    Err(last_err)
}

pub async fn execute_fan(handle: &tauri::AppHandle, arguments: Vec<String>) -> Result<(), String> {
    execute_ectool_with_retry(handle, arguments, "fan")
        .await
        .map(|_| ())
}

pub async fn execute_battery(handle: &tauri::AppHandle, arguments: Vec<String>) -> Result<String, String> {
    execute_ectool_with_retry(handle, arguments, "battery")
        .await
        .map(|stdout| stdout.trim().to_string())
}

pub fn resolve_program(wanted_program: &str) -> &'static str {
    match wanted_program {
        "ectool" => ECTOOL,
        "cbmem" => CBMEM,
        "cat" => GETSYSINFO,
        "keyboard" => KEYBOARD,
        _ => "echo",
    }
}

pub async fn execute_program(
    app: &tauri::AppHandle,
    wanted_program: &str,
    arguments: Vec<String>,
    reply: bool,
) -> String {
    let program = resolve_program(wanted_program);
    execute(app, program, arguments, reply)
        .await
        .unwrap_or_else(|e| e)
}

#[allow(dead_code)]
pub fn execute_relay(
    handle: tauri::AppHandle,
    wanted_program: &str,
    arguments: Vec<String>,
    reply: bool,
) -> String {
    tauri::async_runtime::block_on(execute_program(&handle, wanted_program, arguments, reply))
}

#[cfg(test)]
mod tests {
    use super::{
        extract_ectool_error, is_confirmed_ectool_stdout, is_only_transient_ec_stderr,
        is_transient_ec_error, merge_temp_sensor_lines,
    };

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn classifies_transient_ec_errors_accurately() {
        assert!(is_transient_ec_error("ioctl errno 4d5, EC result 255 (<unknown>)"));
        assert!(is_transient_ec_error("EC_RES_BUSY"));
        assert!(!is_transient_ec_error("EC result 1 (INVALID_COMMAND)"));
        assert!(!is_transient_ec_error("Unable to start ectool: not found"));
    }

    #[test]
    fn detects_stderr_ec_errors_even_on_zero_exit() {
        assert_eq!(
            extract_ectool_error(true, "SOC 320 K (= 47 C)\n", "", "exit code: 0"),
            None
        );
        let partial = extract_ectool_error(
            true,
            "Regulator 315 K (= 42 C)\n",
            "ioctl errno 4d5, EC result 255 (<unknown>)\n",
            "exit code: 0",
        );
        assert!(partial.is_some());
        assert!(is_transient_ec_error(partial.as_deref().unwrap()));

        let non_zero = extract_ectool_error(
            false,
            "",
            "EC result 1 (INVALID_COMMAND)\n",
            "exit code: 1",
        );
        assert!(non_zero.is_some());
        assert!(!is_transient_ec_error(non_zero.as_deref().unwrap()));
    }

    #[test]
    fn checks_only_transient_stderr_lines() {
        assert!(is_only_transient_ec_stderr(
            "ioctl errno 4d5, EC result 255 (<unknown>)\n\nioctl errno 4d5, EC result 255 (<unknown>)\n"
        ));
        assert!(!is_only_transient_ec_stderr(
            "ioctl errno 4d5, EC result 255 (<unknown>)\nEC result 1 (INVALID_COMMAND)\n"
        ));
        assert!(!is_only_transient_ec_stderr("   \n\t  "));
    }

    #[test]
    fn confirms_valid_ectool_stdout_per_command() {
        assert!(is_confirmed_ectool_stdout(&args(&["fanduty", "50"]), "Fan duty cycle set.\n"));
        assert!(!is_confirmed_ectool_stdout(&args(&["fanduty", "50"]), ""));
        assert!(is_confirmed_ectool_stdout(
            &args(&["autofanctrl"]),
            "Automatic fan control is now on for all fans.\n"
        ));
        assert!(!is_confirmed_ectool_stdout(&args(&["autofanctrl"]), "Command failed."));
        assert!(is_confirmed_ectool_stdout(&args(&["pwmgetfanrpm", "all"]), "Fan 0 RPM: 0\n"));
        assert!(!is_confirmed_ectool_stdout(&args(&["pwmgetfanrpm", "all"]), ""));
        assert!(is_confirmed_ectool_stdout(
            &args(&["battery"]),
            "Present voltage         8024 mV\nRemaining capacity      4408 mAh\n"
        ));
        assert!(!is_confirmed_ectool_stdout(&args(&["battery"]), "Present voltage 8024 mV\n"));
        assert!(is_confirmed_ectool_stdout(&args(&["chargestate", "show"]), "ac = 0\n"));
        assert!(is_confirmed_ectool_stdout(
            &args(&["chargecontrol"]),
            "Charge mode = NORMAL (0)\n"
        ));
        assert!(!is_confirmed_ectool_stdout(&args(&["chargecontrol"]), ""));
        assert!(is_confirmed_ectool_stdout(&args(&["chargecontrol", "normal", "85", "90"]), ""));
        assert!(is_confirmed_ectool_stdout(
            &args(&["pwmsetkblight", "50"]),
            "Keyboard backlight set.\n"
        ));
        assert!(!is_confirmed_ectool_stdout(&args(&["pwmsetkblight", "50"]), ""));
        assert!(is_confirmed_ectool_stdout(&args(&["pwmsetduty", "kb", "32768"]), "PWM set.\n"));
        assert!(!is_confirmed_ectool_stdout(&args(&["pwmsetduty", "kb", "32768"]), ""));
        assert!(is_confirmed_ectool_stdout(
            &args(&["pwmgetduty", "kb"]),
            "Current PWM duty: 32768\n"
        ));
        assert!(!is_confirmed_ectool_stdout(&args(&["pwmgetduty", "kb"]), ""));
    }

    #[test]
    fn merges_partial_temp_sensor_lines_preserving_order() {
        let mut merged = Vec::new();
        let c1 = merge_temp_sensor_lines(
            &mut merged,
            "--sensor name--\nDDR 314 K (= 41 C) error(rc=-2)\nSOC 318 K (= 45 C) error(rc=-2)\n",
        );
        assert_eq!(c1, 2);
        let c2 = merge_temp_sensor_lines(
            &mut merged,
            "SOC 320 K (= 47 C) N/A\nCharger 306 K (= 33 C) error(rc=-2)\nRegulator 313 K (= 40 C) error(rc=-2)\n",
        );
        assert_eq!(c2, 3);
        assert_eq!(merged.len(), 4);
        assert_eq!(merged[0].0, "DDR");
        assert_eq!(merged[1].0, "SOC");
        assert!(merged[1].1.contains("47 C"));
        assert_eq!(merged[2].0, "Charger");
        assert_eq!(merged[3].0, "Regulator");
    }
}
