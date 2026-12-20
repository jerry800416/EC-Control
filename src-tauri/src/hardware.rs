use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SensorReading {
    pub name: String,
    pub temp_c: u16,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct DashboardTelemetry {
    pub ec_connected: bool,
    pub sensors: Vec<SensorReading>,
    pub active_temp: Option<u16>,
    pub fan_rpm: Option<u32>,
    pub fan_exists: bool,
    pub ac_present: Option<bool>,
    pub battery_soc: Option<u8>,
    pub battery_state: String,
    pub charge_mode: String,
    pub sustainer_upper: Option<u8>,
    pub battery_power_watts: Option<f32>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct BatteryInfo {
    pub oem_name: String,
    pub model: String,
    pub chemistry: String,
    pub design_capacity_mah: Option<u32>,
    pub last_full_mah: Option<u32>,
    pub remaining_mah: Option<u32>,
    pub health_percent: Option<f32>,
    pub cycle_count: Option<u32>,
    pub present_voltage_mv: Option<u32>,
    pub present_current_ma: Option<i32>,
    pub power_watts: Option<f32>,
    pub ac_present: Option<bool>,
    pub soc_percent: Option<u8>,
    pub chg_input_current_ma: Option<u32>,
    pub flags: String,
    pub battery_state: String,
    pub charge_mode: String,
    pub sustainer_state: String,
    pub sustainer_lower: Option<u8>,
    pub sustainer_upper: Option<u8>,
    pub raw_chargecontrol: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct UsbPdPortInfo {
    pub port: u8,
    pub connected: bool,
    pub role: String,
    pub state: String,
    pub polarity: String,
    pub pd_rev: String,
    pub voltage_mv: Option<u32>,
    pub current_ma: Option<u32>,
    pub max_voltage_mv: Option<u32>,
    pub max_current_ma: Option<u32>,
    pub max_mw: Option<u32>,
    pub capabilities: Vec<String>,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct KbBacklightInfo {
    pub supported: bool,
    pub percent: u8,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ChassisLedInfo {
    pub name: String,
    pub supported: bool,
    pub colors: Vec<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct StylusChargerInfo {
    pub supported: bool,
    pub state: String,
    pub battery_percent: Option<u8>,
    pub fw_version: String,
    pub errors: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SwitchesInfo {
    pub supported: bool,
    pub lid_open: Option<bool>,
    pub tablet_mode: Option<bool>,
    pub tablet_angle: Option<u16>,
    pub tablet_hysteresis: Option<u16>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct HardwareExtras {
    pub kb_backlight: KbBacklightInfo,
    pub leds: Vec<ChassisLedInfo>,
    pub stylus_charger: StylusChargerInfo,
    pub switches: SwitchesInfo,
}

fn parse_first_u32(s: &str) -> Option<u32> {
    let digits: String = s
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(|c| c.is_ascii_digit())
        .collect();
    if digits.is_empty() {
        None
    } else {
        digits.parse::<u32>().ok()
    }
}

fn parse_first_i32(s: &str) -> Option<i32> {
    let mut started = false;
    let mut buf = String::new();
    for ch in s.chars() {
        if !started {
            if ch == '-' || ch.is_ascii_digit() {
                started = true;
                buf.push(ch);
            }
        } else if ch.is_ascii_digit() {
            buf.push(ch);
        } else {
            break;
        }
    }
    if buf.is_empty() || buf == "-" {
        None
    } else {
        buf.parse::<i32>().ok()
    }
}

fn extract_value_after_key<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let key_lower = key.to_ascii_lowercase();
    for line in text.lines() {
        let trimmed = line.trim();
        let lower = trimmed.to_ascii_lowercase();
        if let Some(rest) = lower.strip_prefix(&key_lower) {
            if rest.is_empty()
                || rest.starts_with(':')
                || rest.starts_with(' ')
                || rest.starts_with('\t')
                || rest.starts_with('=')
            {
                let original_rest = &trimmed[key.len()..];
                let cleaned = original_rest
                    .trim_start_matches(|c: char| c == ':' || c == '=' || c.is_whitespace())
                    .trim();
                return Some(cleaned);
            }
        }
    }
    None
}

pub fn parse_fan_zero_rpm(output: &str) -> (bool, Option<u32>) {
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("Fan 0") {
            let lower = trimmed.to_ascii_lowercase();
            if lower.contains("stalled") {
                return (true, Some(0));
            }
            if let Some((_, rhs)) = trimmed.split_once("RPM:") {
                return (true, parse_first_u32(rhs));
            }
            return (true, None);
        }
    }
    (false, None)
}

pub fn parse_chargestate(output: &str) -> (Option<bool>, Option<u8>, Option<u32>) {
    let ac_present = extract_value_after_key(output, "ac")
        .and_then(parse_first_u32)
        .map(|v| v != 0);
    let soc_percent = extract_value_after_key(output, "batt_state_of_charge")
        .and_then(parse_first_u32)
        .map(|v| v.min(100) as u8);
    let chg_input_current_ma =
        extract_value_after_key(output, "chg_input_current").and_then(parse_first_u32);
    (ac_present, soc_percent, chg_input_current_ma)
}

pub fn parse_chargecontrol(output: &str) -> (String, String, Option<u8>, Option<u8>) {
    let mut charge_mode = String::new();
    let mut sustainer_state = "unknown".to_string();
    let mut sustainer_lower = None;
    let mut sustainer_upper = None;

    for line in output.lines() {
        let lower = line.to_ascii_lowercase();
        if lower.contains("charge mode") {
            if let Some((_, rhs)) = lower.split_once('=') {
                let token = rhs
                    .trim_start()
                    .split(|c: char| !c.is_ascii_alphabetic())
                    .next()
                    .unwrap_or("");
                if matches!(token, "normal" | "idle" | "discharge") {
                    charge_mode = token.to_string();
                }
            }
        }
        if lower.contains("battery sustainer") {
            if let Some((_, rhs)) = lower.split_once('=') {
                let trimmed = rhs.trim_start();
                if trimmed.starts_with("on") {
                    sustainer_state = "on".to_string();
                    if let Some(paren_start) = trimmed.find('(') {
                        if let Some(paren_end) = trimmed[paren_start..].find(')') {
                            let inner = &trimmed[paren_start + 1..paren_start + paren_end];
                            if let Some((low_s, high_s)) = inner.split_once('~') {
                                if let (Some(low), Some(high)) =
                                    (parse_first_u32(low_s), parse_first_u32(high_s))
                                {
                                    if low <= high && high <= 100 {
                                        sustainer_lower = Some(low as u8);
                                        sustainer_upper = Some(high as u8);
                                    }
                                }
                            }
                        }
                    }
                    if sustainer_lower.is_none() || sustainer_upper.is_none() {
                        sustainer_state = "unknown".to_string();
                    }
                } else if trimmed.starts_with("off") {
                    sustainer_state = "off".to_string();
                }
            }
        }
    }

    (charge_mode, sustainer_state, sustainer_lower, sustainer_upper)
}

pub fn classify_battery_state(
    ac_present: Option<bool>,
    soc_percent: Option<u8>,
    present_current_ma: Option<i32>,
    flags: &str,
    charge_mode: &str,
    sustainer_state: &str,
) -> String {
    let flags_upper = flags.to_ascii_uppercase();
    if charge_mode == "idle" && ac_present == Some(true) {
        return "idle".to_string();
    }
    if charge_mode == "discharge"
        || flags_upper.contains("DISCHARGING")
        || present_current_ma.is_some_and(|c| c < -50)
    {
        return "discharging".to_string();
    }
    if flags_upper.contains("CHARGING") || present_current_ma.is_some_and(|c| c > 50) {
        return "charging".to_string();
    }
    if charge_mode == "idle" && ac_present != Some(false) {
        return "idle".to_string();
    }
    if ac_present == Some(true) {
        if sustainer_state == "on" && soc_percent.is_some_and(|s| s < 99) {
            return "idle".to_string();
        }
        if soc_percent.is_some_and(|s| s >= 99) {
            return "full".to_string();
        }
        return "idle".to_string();
    }
    if ac_present == Some(false) {
        return "discharging".to_string();
    }
    "unknown".to_string()
}

pub fn parse_battery_info(battery_out: &str, chargestate_out: &str, chargecontrol_out: &str) -> BatteryInfo {
    let oem_name = extract_value_after_key(battery_out, "OEM name")
        .unwrap_or("")
        .to_string();
    let model = extract_value_after_key(battery_out, "Model number")
        .unwrap_or("")
        .to_string();
    let chemistry = extract_value_after_key(battery_out, "Chemistry")
        .unwrap_or("")
        .to_string();
    let design_capacity_mah =
        extract_value_after_key(battery_out, "Design capacity").and_then(parse_first_u32);
    let last_full_mah =
        extract_value_after_key(battery_out, "Last full charge").and_then(parse_first_u32);
    let remaining_mah =
        extract_value_after_key(battery_out, "Remaining capacity").and_then(parse_first_u32);
    let cycle_count =
        extract_value_after_key(battery_out, "Cycle count").and_then(parse_first_u32);
    let present_voltage_mv =
        extract_value_after_key(battery_out, "Present voltage").and_then(parse_first_u32);
    let present_current_ma =
        extract_value_after_key(battery_out, "Present current").and_then(parse_first_i32);
    let flags = extract_value_after_key(battery_out, "Flags")
        .unwrap_or("")
        .to_string();

    let health_percent = match (last_full_mah, design_capacity_mah) {
        (Some(full), Some(design)) if design > 0 => {
            Some(((full as f32 / design as f32) * 1000.0).round() / 10.0)
        }
        _ => None,
    };

    let power_watts = match (present_voltage_mv, present_current_ma) {
        (Some(mv), Some(ma)) => Some(((mv as f32 * ma as f32) / 100_000.0).round() / 10.0),
        _ => None,
    };

    let (cs_ac, soc_percent, chg_input_current_ma) = parse_chargestate(chargestate_out);
    let ac_present = cs_ac.or_else(|| {
        if flags.is_empty() {
            None
        } else {
            Some(flags.contains("AC_PRESENT"))
        }
    });
    let (charge_mode, sustainer_state, sustainer_lower, sustainer_upper) =
        parse_chargecontrol(chargecontrol_out);
    let battery_state = classify_battery_state(
        ac_present,
        soc_percent,
        present_current_ma,
        &flags,
        &charge_mode,
        &sustainer_state,
    );

    BatteryInfo {
        oem_name,
        model,
        chemistry,
        design_capacity_mah,
        last_full_mah,
        remaining_mah,
        health_percent,
        cycle_count,
        present_voltage_mv,
        present_current_ma,
        power_watts,
        ac_present,
        soc_percent,
        chg_input_current_ma,
        flags,
        battery_state,
        charge_mode,
        sustainer_state,
        sustainer_lower,
        sustainer_upper,
        raw_chargecontrol: chargecontrol_out.trim().to_string(),
    }
}

fn format_milli_unit(milli: u32, unit: &str) -> String {
    let whole = milli / 1000;
    let rem = milli % 1000;
    if rem == 0 {
        format!("{whole}{unit}")
    } else {
        let frac = format!("{rem:03}");
        let trimmed = frac.trim_end_matches('0');
        format!("{whole}.{trimmed}{unit}")
    }
}

pub fn format_pdo_capability(raw: &str) -> String {
    let trimmed = raw.trim();
    let tokens: Vec<&str> = trimmed.split_whitespace().collect();
    if tokens.is_empty() {
        return String::new();
    }

    let first_lower = tokens[0].to_ascii_lowercase();
    if first_lower == "fixed:" {
        let mut mv = None;
        let mut ma = None;
        let mut flags = Vec::new();
        for tok in &tokens[1..] {
            if mv.is_none() {
                if let Some(val) = tok.strip_suffix("mV").and_then(|s| s.parse::<u32>().ok()) {
                    mv = Some(val);
                    continue;
                }
            }
            if ma.is_none() {
                if let Some(val) = tok.strip_suffix("mA").and_then(|s| s.parse::<u32>().ok()) {
                    ma = Some(val);
                    continue;
                }
            }
            flags.push(*tok);
        }
        if let (Some(mv_val), Some(ma_val)) = (mv, ma) {
            let mw = (mv_val as u64) * (ma_val as u64) / 1000;
            let watt_str = if mw % 1000 == 0 {
                format!("{}W", mw / 1000)
            } else {
                let s = format!("{:.1}", (mw as f64) / 1000.0);
                format!("{}W", s.trim_end_matches(".0"))
            };
            let mut out = format!(
                "Fixed: {} / {} ({watt_str})",
                format_milli_unit(mv_val, "V"),
                format_milli_unit(ma_val, "A")
            );
            if !flags.is_empty() {
                out.push_str(" · ");
                out.push_str(&flags.join(" "));
            }
            return out;
        }
    } else if first_lower == "augmented:" {
        let mut min_mv = None;
        let mut max_mv = None;
        let mut max_ma = None;
        let mut i = 1;
        while i < tokens.len() {
            let key = tokens[i].to_ascii_lowercase();
            if (key == "min" || key == "max") && i + 1 < tokens.len() {
                let next = tokens[i + 1];
                if let Some(val) = next.strip_suffix("mV").and_then(|s| s.parse::<u32>().ok()) {
                    if key == "min" {
                        min_mv = Some(val);
                    } else {
                        max_mv = Some(val);
                    }
                    i += 2;
                    continue;
                }
                if let Some(val) = next.strip_suffix("mA").and_then(|s| s.parse::<u32>().ok()) {
                    if key == "max" {
                        max_ma = Some(val);
                    }
                    i += 2;
                    continue;
                }
            }
            i += 1;
        }
        if let (Some(lo), Some(hi), Some(curr)) = (min_mv, max_mv, max_ma) {
            return format!(
                "Augmented: {}–{} / {}",
                format_milli_unit(lo, "V"),
                format_milli_unit(hi, "V"),
                format_milli_unit(curr, "A")
            );
        }
    }

    tokens
        .into_iter()
        .map(|tok| {
            if let Some(val) = tok.strip_suffix("mV").and_then(|s| s.parse::<u32>().ok()) {
                format_milli_unit(val, "V")
            } else if let Some(val) = tok.strip_suffix("mA").and_then(|s| s.parse::<u32>().ok()) {
                format_milli_unit(val, "A")
            } else if let Some(val) = tok.strip_suffix("mW").and_then(|s| s.parse::<u32>().ok()) {
                format_milli_unit(val, "W")
            } else {
                tok.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn parse_usb_pd_ports(
    usbpdpower_out: &str,
    typec0_out: &str,
    typec1_out: &str,
) -> Vec<UsbPdPortInfo> {
    let typec_outputs = [typec0_out, typec1_out];
    let mut ports = Vec::new();

    for port_num in 0u8..=1u8 {
        let prefix = format!("Port {port_num}:");
        let summary = usbpdpower_out
            .lines()
            .find_map(|line| {
                let trimmed = line.trim();
                trimmed.strip_prefix(&prefix).map(|s| s.trim().to_string())
            })
            .unwrap_or_default();

        let typec = typec_outputs[port_num as usize];
        let mut connected = !summary.is_empty()
            && !summary.to_ascii_lowercase().starts_with("disconnected");
        let mut role = String::new();
        let mut state = String::new();
        let mut polarity = String::new();
        let mut pd_rev = String::new();
        let mut capabilities = Vec::new();
        let mut in_caps = false;

        for line in typec.lines() {
            let trimmed = line.trim();
            let lower = trimmed.to_ascii_lowercase();
            if lower.starts_with("port c") {
                if lower.contains(", connected") || lower.contains("attached") {
                    connected = true;
                }
                if let Some((_, st)) = trimmed.split_once("State:") {
                    state = st.trim().to_string();
                }
                in_caps = false;
            } else if trimmed.starts_with("Role:") {
                if let Some((role_part, rest)) = trimmed.split_once("Polarity:") {
                    role = role_part
                        .trim_start_matches("Role:")
                        .trim()
                        .trim_end_matches(',')
                        .trim()
                        .to_string();
                    polarity = rest.trim().to_string();
                } else {
                    role = trimmed.trim_start_matches("Role:").trim().to_string();
                }
                in_caps = false;
            } else if lower.starts_with("sop ") && lower.contains("pd rev:") {
                if let Some((_, rev)) = trimmed.split_once("PD Rev:") {
                    pd_rev = rev.trim().to_string();
                }
                in_caps = false;
            } else if lower.starts_with("source capabilities:") {
                in_caps = true;
            } else if in_caps && !trimmed.is_empty() {
                capabilities.push(format_pdo_capability(trimmed));
            }
        }

        let mut voltage_mv = None;
        let mut current_ma = None;
        let mut max_voltage_mv = None;
        let mut max_current_ma = None;
        let mut max_mw = None;

        if connected && !summary.is_empty() {
            let (cur_part, max_part) = match summary.split_once("max ") {
                Some((left, right)) => (left, Some(right)),
                None => (summary.as_str(), None),
            };
            for token in cur_part.split(|c: char| c == ' ' || c == ',' || c == '/') {
                if let Some(v) = token.strip_suffix("mV") {
                    if let Ok(parsed) = v.trim().parse::<u32>() {
                        voltage_mv = Some(parsed);
                    }
                } else if let Some(a) = token.strip_suffix("mA") {
                    if let Ok(parsed) = a.trim().parse::<u32>() {
                        current_ma = Some(parsed);
                    }
                }
            }
            if let Some(mp) = max_part {
                for token in mp.split(|c: char| c == ' ' || c == ',' || c == '/') {
                    if let Some(v) = token.strip_suffix("mV") {
                        if let Ok(parsed) = v.trim().parse::<u32>() {
                            max_voltage_mv = Some(parsed);
                        }
                    } else if let Some(a) = token.strip_suffix("mA") {
                        if let Ok(parsed) = a.trim().parse::<u32>() {
                            max_current_ma = Some(parsed);
                        }
                    } else if let Some(w) = token.strip_suffix("mW") {
                        if let Ok(parsed) = w.trim().parse::<u32>() {
                            max_mw = Some(parsed);
                        }
                    }
                }
            }
        }

        ports.push(UsbPdPortInfo {
            port: port_num,
            connected,
            role,
            state,
            polarity,
            pd_rev,
            voltage_mv,
            current_ma,
            max_voltage_mv,
            max_current_ma,
            max_mw,
            capabilities,
            summary,
        });
    }

    ports
}

pub fn percent_to_pwm_duty(percent: u8) -> u16 {
    ((percent.min(100) as u32 * 65535 + 50) / 100) as u16
}

pub fn pwm_duty_to_percent(duty: u32) -> u8 {
    ((duty.min(65535) * 100 + 32767) / 65535).min(100) as u8
}

pub fn parse_pwm_duty(output: &str) -> Option<u16> {
    let trimmed = output.trim();
    let lower = trimmed.to_ascii_lowercase();
    if lower.contains("current pwm duty") {
        return parse_first_u32(trimmed).map(|v| v.min(65535) as u16);
    }
    None
}

pub fn parse_kb_backlight(output: &str) -> KbBacklightInfo {
    let trimmed = output.trim();
    let lower = trimmed.to_ascii_lowercase();
    if lower.contains("keyboard backlight disabled") {
        return KbBacklightInfo {
            supported: true,
            percent: 0,
        };
    }
    if lower.contains("current keyboard backlight") {
        if let Some(val) = parse_first_u32(trimmed) {
            return KbBacklightInfo {
                supported: true,
                percent: val.min(100) as u8,
            };
        }
    }
    KbBacklightInfo {
        supported: false,
        percent: 0,
    }
}

pub fn parse_led_query(name: &str, output: &str) -> ChassisLedInfo {
    let lower = output.to_ascii_lowercase();
    if output.trim().is_empty()
        || lower.contains("unsupported led")
        || lower.contains("invalid_param")
        || lower.contains("invalid_command")
    {
        return ChassisLedInfo {
            name: name.to_string(),
            supported: false,
            colors: Vec::new(),
        };
    }
    let mut colors = Vec::new();
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.to_ascii_lowercase().starts_with("brightness range") {
            continue;
        }
        if let Some((color, val)) = trimmed.split_once(':') {
            let val_trimmed = val.trim();
            let parsed = if let Some(hex) = val_trimmed
                .strip_prefix("0x")
                .or_else(|| val_trimmed.strip_prefix("0X"))
            {
                u32::from_str_radix(hex, 16).ok()
            } else {
                val_trimmed.parse::<u32>().ok()
            };
            if parsed.is_some_and(|v| v > 0) {
                colors.push(color.trim().to_ascii_lowercase());
            }
        }
    }
    ChassisLedInfo {
        name: name.to_string(),
        supported: !colors.is_empty(),
        colors,
    }
}

pub fn parse_stylus_charger(output: &str) -> StylusChargerInfo {
    let lower = output.to_ascii_lowercase();
    if output.trim().is_empty()
        || lower.contains("invalid_command")
        || lower.contains("invalid_param")
        || lower.contains("unknown command")
    {
        return StylusChargerInfo {
            supported: false,
            state: String::new(),
            battery_percent: None,
            fw_version: String::new(),
            errors: String::new(),
        };
    }
    let state = extract_value_after_key(output, "State")
        .unwrap_or("")
        .to_string();
    let battery_percent = extract_value_after_key(output, "Battery")
        .and_then(parse_first_u32)
        .map(|v| v.min(100) as u8);
    let fw_version = extract_value_after_key(output, "FW Version")
        .unwrap_or("")
        .to_string();
    let errors = extract_value_after_key(output, "Errors")
        .unwrap_or("")
        .to_string();
    let supported = !state.is_empty() || battery_percent.is_some() || !fw_version.is_empty();
    StylusChargerInfo {
        supported,
        state,
        battery_percent,
        fw_version,
        errors,
    }
}

pub fn parse_switches_info(switches_out: &str, angle_out: &str) -> SwitchesInfo {
    let lid_open = extract_value_after_key(switches_out, "Lid open").and_then(|v| {
        let upper = v.to_ascii_uppercase();
        if upper.starts_with("ON") {
            Some(true)
        } else if upper.starts_with("OFF") {
            Some(false)
        } else {
            None
        }
    });
    let tablet_mode = extract_value_after_key(switches_out, "Tablet mode").and_then(|v| {
        let upper = v.to_ascii_uppercase();
        if upper.starts_with("ON") {
            Some(true)
        } else if upper.starts_with("OFF") {
            Some(false)
        } else {
            None
        }
    });

    let mut tablet_angle = None;
    let mut tablet_hysteresis = None;
    for token in angle_out.split_whitespace() {
        if let Some(v) = token.strip_prefix("tablet_mode_angle=") {
            tablet_angle = v.parse::<u16>().ok();
        } else if let Some(v) = token.strip_prefix("hys=") {
            tablet_hysteresis = v.parse::<u16>().ok();
        }
    }

    let supported = lid_open.is_some() || tablet_mode.is_some() || tablet_angle.is_some();
    SwitchesInfo {
        supported,
        lid_open,
        tablet_mode,
        tablet_angle,
        tablet_hysteresis,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        parse_battery_info, parse_fan_zero_rpm, parse_kb_backlight, parse_led_query,
        parse_stylus_charger, parse_switches_info, parse_usb_pd_ports,
    };

    #[test]
    fn parses_battery_and_chargestate_and_chargecontrol() {
        let battery = "\
Battery 0 info:
  OEM name:               333-2C-14-A
  Model number:           DK04050XL
  Chemistry   :           LION
  Serial number:          0730
  Design capacity:        6620 mAh
  Last full charge:       5275 mAh
  Design output voltage   7700 mV
  Cycle count             396
  Present voltage         8571 mV
  Present current         423 mA
  Remaining capacity      5222 mAh
  Flags                   0x0b AC_PRESENT BATT_PRESENT CHARGING";
        let chargestate = "\
ac = 1
chg_voltage = 8800mV
chg_current = 0mA
chg_input_current = 2800mA
batt_state_of_charge = 100%";
        let chargecontrol = "\
Charge mode = NORMAL (0)
Battery sustainer = on (75% ~ 80%)";

        let info = parse_battery_info(battery, chargestate, chargecontrol);
        assert_eq!(info.oem_name, "333-2C-14-A");
        assert_eq!(info.model, "DK04050XL");
        assert_eq!(info.chemistry, "LION");
        assert_eq!(info.design_capacity_mah, Some(6620));
        assert_eq!(info.last_full_mah, Some(5275));
        assert_eq!(info.remaining_mah, Some(5222));
        assert_eq!(info.health_percent, Some(79.7));
        assert_eq!(info.cycle_count, Some(396));
        assert_eq!(info.present_voltage_mv, Some(8571));
        assert_eq!(info.present_current_ma, Some(423));
        assert_eq!(info.power_watts, Some(3.6));
        assert_eq!(info.ac_present, Some(true));
        assert_eq!(info.soc_percent, Some(100));
        assert_eq!(info.chg_input_current_ma, Some(2800));
        assert_eq!(info.charge_mode, "normal");
        assert_eq!(info.sustainer_state, "on");
        assert_eq!(info.sustainer_lower, Some(75));
        assert_eq!(info.sustainer_upper, Some(80));
    }

    #[test]
    fn parses_usb_pd_power_and_typec_status() {
        let usbpdpower = "\
Port 0: Disconnected
Port 1: SNK Charger PD 19584mV / 3000mA, max 20000mV / 3000mA / 60000mW";
        let typec0 = "\
Port C0: disabled, disconnected  State:LowPowerMode
Role:SNK , Polarity:CC1
CC State: None";
        let typec1 = "\
Port C1: enabled, connected  State:Attached.SNK
Role:SNK DFP VCONN, Polarity:CC2
CC State: UNKNOWN
SOP  PD Rev: 3.1
SOP' PD Rev: 3.0
Source Capabilities:
    Fixed: 5000mV 3000mA UP DRD
    Fixed: 20000mV 5000mA";

        let ports = parse_usb_pd_ports(usbpdpower, typec0, typec1);
        assert_eq!(ports.len(), 2);
        assert!(!ports[0].connected);
        assert_eq!(ports[0].state, "LowPowerMode");
        assert_eq!(ports[0].polarity, "CC1");

        assert!(ports[1].connected);
        assert_eq!(ports[1].role, "SNK DFP VCONN");
        assert_eq!(ports[1].polarity, "CC2");
        assert_eq!(ports[1].pd_rev, "3.1");
        assert_eq!(ports[1].voltage_mv, Some(19584));
        assert_eq!(ports[1].current_ma, Some(3000));
        assert_eq!(ports[1].max_voltage_mv, Some(20000));
        assert_eq!(ports[1].max_current_ma, Some(3000));
        assert_eq!(ports[1].max_mw, Some(60000));
        assert_eq!(
            ports[1].capabilities,
            vec![
                "Fixed: 5V / 3A (15W) · UP DRD".to_string(),
                "Fixed: 20V / 5A (100W)".to_string(),
            ]
        );
    }

    #[test]
    fn formats_pdo_capabilities_in_volts_and_amps() {
        use super::format_pdo_capability;
        assert_eq!(
            format_pdo_capability("Fixed: 5000mV 3000mA UP DRD"),
            "Fixed: 5V / 3A (15W) · UP DRD"
        );
        assert_eq!(
            format_pdo_capability("Fixed: 20000mV 5000mA"),
            "Fixed: 20V / 5A (100W)"
        );
        assert_eq!(
            format_pdo_capability("Fixed: 15000mV 3250mA"),
            "Fixed: 15V / 3.25A (48.8W)"
        );
        assert_eq!(
            format_pdo_capability("Augmented: max 11000mV min 5000mV max 5000mA"),
            "Augmented: 5V–11V / 5A"
        );
        assert_eq!(
            format_pdo_capability("Augmented: max 21000mV min 3300mV max 3250mA"),
            "Augmented: 3.3V–21V / 3.25A"
        );
        assert_eq!(
            format_pdo_capability("Variable: max 20000mV min 5000mV max 3000mA"),
            "Variable: max 20V min 5V max 3A"
        );
    }

    #[test]
    fn parses_kb_backlight_disabled_and_active() {
        assert_eq!(
            parse_kb_backlight("Keyboard backlight disabled."),
            super::KbBacklightInfo {
                supported: true,
                percent: 0
            }
        );
        assert_eq!(
            parse_kb_backlight("Current keyboard backlight percent: 45"),
            super::KbBacklightInfo {
                supported: true,
                percent: 45
            }
        );
        assert!(!parse_kb_backlight("EC result 1 (INVALID_COMMAND)").supported);
    }

    #[test]
    fn converts_and_parses_kb_pwm_duty() {
        use super::{parse_pwm_duty, percent_to_pwm_duty, pwm_duty_to_percent};
        assert_eq!(percent_to_pwm_duty(0), 0);
        assert_eq!(percent_to_pwm_duty(25), 16384);
        assert_eq!(percent_to_pwm_duty(50), 32768);
        assert_eq!(percent_to_pwm_duty(100), 65535);
        assert_eq!(percent_to_pwm_duty(150), 65535);

        assert_eq!(pwm_duty_to_percent(0), 0);
        assert_eq!(pwm_duty_to_percent(16384), 25);
        assert_eq!(pwm_duty_to_percent(32768), 50);
        assert_eq!(pwm_duty_to_percent(65535), 100);
        assert_eq!(pwm_duty_to_percent(70000), 100);

        assert_eq!(parse_pwm_duty("Current PWM duty: 32768\n"), Some(32768));
        assert_eq!(parse_pwm_duty("Current PWM duty: 0"), Some(0));
        assert_eq!(parse_pwm_duty("EC result 1 (INVALID_COMMAND)"), None);
    }

    #[test]
    fn parses_stylus_charger_and_switches_and_angle() {
        let led_left = "\
Brightness range for LED 3:
\tred\t: 0x0
\twhite\t: 0x1
\tamber\t: 0x1";
        let led = parse_led_query("left", led_left);
        assert!(led.supported);
        assert_eq!(led.colors, vec!["white".to_string(), "amber".to_string()]);
        assert!(!parse_led_query("battery", "Error: Unsupported LED.").supported);

        let pchg = "\
State: ENABLED (2)
Battery: 65%
Errors: 0x0
FW Version: 0x1104";
        let stylus = parse_stylus_charger(pchg);
        assert!(stylus.supported);
        assert_eq!(stylus.state, "ENABLED (2)");
        assert_eq!(stylus.battery_percent, Some(65));
        assert_eq!(stylus.fw_version, "0x1104");
        assert_eq!(stylus.errors, "0x0");

        let switches = parse_switches_info(
            "MKBP switches state: 0x0003 (supported: 0x0003)\nLid open: ON\nTablet mode: ON",
            "tablet_mode_angle=180 hys=20",
        );
        assert!(switches.supported);
        assert_eq!(switches.lid_open, Some(true));
        assert_eq!(switches.tablet_mode, Some(true));
        assert_eq!(switches.tablet_angle, Some(180));
        assert_eq!(switches.tablet_hysteresis, Some(20));
    }

    #[test]
    fn parses_fan_zero_rpm_only() {
        let rpm = "Fan 0 RPM: 5461\nFan 1 RPM: 5313\n";
        assert_eq!(parse_fan_zero_rpm(rpm), (true, Some(5461)));
        assert_eq!(parse_fan_zero_rpm("Fan 0 stalled!\n"), (true, Some(0)));
        assert_eq!(parse_fan_zero_rpm(""), (false, None));
    }

    #[test]
    fn classifies_battery_states_accurately() {
        use super::classify_battery_state;
        assert_eq!(
            classify_battery_state(
                Some(true),
                Some(96),
                Some(-3691),
                "0x07 AC_PRESENT BATT_PRESENT DISCHARGING",
                "discharge",
                "on"
            ),
            "discharging"
        );
        assert_eq!(
            classify_battery_state(
                Some(true),
                Some(60),
                Some(1500),
                "0x0b AC_PRESENT BATT_PRESENT CHARGING",
                "normal",
                "off"
            ),
            "charging"
        );
        assert_eq!(
            classify_battery_state(Some(true), Some(80), Some(0), "0x03 AC_PRESENT BATT_PRESENT", "idle", "off"),
            "idle"
        );
        assert_eq!(
            classify_battery_state(
                Some(true),
                Some(88),
                Some(-200),
                "0x07 AC_PRESENT BATT_PRESENT DISCHARGING",
                "idle",
                "off"
            ),
            "idle"
        );
        assert_eq!(
            classify_battery_state(Some(false), Some(80), Some(-1200), "0x02 BATT_PRESENT DISCHARGING", "idle", "off"),
            "discharging"
        );
        assert_eq!(
            classify_battery_state(Some(true), Some(88), Some(0), "0x03 AC_PRESENT BATT_PRESENT", "normal", "on"),
            "idle"
        );
        assert_eq!(
            classify_battery_state(Some(true), Some(100), Some(0), "0x03 AC_PRESENT BATT_PRESENT", "normal", "off"),
            "full"
        );
        assert_eq!(
            classify_battery_state(Some(false), Some(70), Some(0), "0x02 BATT_PRESENT", "normal", "off"),
            "discharging"
        );
    }
}
