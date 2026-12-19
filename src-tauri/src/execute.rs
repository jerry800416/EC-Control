//execute shell commands
use crate::app_log;
use std::sync::OnceLock;
use std::time::Duration;
use tauri::async_runtime::Mutex as AsyncMutex;
use tauri_plugin_shell::ShellExt;

static ECTOOL_LOCK: OnceLock<AsyncMutex<()>> = OnceLock::new();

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
    const RETRY_DELAYS_MS: [u64; 2] = [150, 300];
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
                        if attempt > 1 {
                            app_log::info(
                                Some(handle),
                                category,
                                &format!("cmd=\"ectool {args_joined}\" succeeded on retry attempt {attempt}/{total_attempts}"),
                            );
                        }
                        return Ok(stdout);
                    }
                    Some(error) => error,
                }
            }
            Err(error) => format!("Unable to start ectool: {error}"),
        };

        if attempt <= RETRY_DELAYS_MS.len() && is_transient_ec_error(&err) {
            let delay_ms = RETRY_DELAYS_MS[attempt - 1];
            app_log::warn(
                Some(handle),
                category,
                &format!("cmd=\"ectool {args_joined}\" attempt={attempt}/{total_attempts} transient_error=\"{err}\" retrying in {delay_ms}ms"),
            );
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

pub async fn execute_fan(handle: &tauri::AppHandle, arguments: Vec<String>) -> Result<(), String> {
    execute_ectool_with_retry(handle, arguments, "fan")
        .await
        .map(|_| ())
}

pub async fn execute_battery(handle: &tauri::AppHandle, arguments: Vec<String>) -> Result<String, String> {
    let args_joined = arguments.join(" ");
    let output = {
        let _ec_guard = ectool_lock().lock().await;
        handle
            .shell()
            .command(ECTOOL)
            .args(arguments)
            .output()
            .await
    }
    .map_err(|error| {
        let err = format!("Unable to start ectool: {error}");
        app_log::error(
            Some(handle),
            "battery",
            &format!("cmd=\"ectool {args_joined}\" failed: {err}"),
        );
        err
    })?;
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if let Some(err) = extract_ectool_error(
        output.status.success(),
        &stdout,
        &stderr,
        &format!("{:?}", output.status),
    ) {
        app_log::error(
            Some(handle),
            "battery",
            &format!("cmd=\"ectool {args_joined}\" failed: {err}"),
        );
        return Err(err);
    }
    Ok(stdout)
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
    use super::{extract_ectool_error, is_transient_ec_error};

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
}
