use std::fs;

#[allow(dead_code)]
fn get_temp_sys() -> Option<u16> {
  let paths = fs::read_dir("/sys/class/hwmon/").ok()?;
  for path in paths.flatten() {
    let name = fs::read_to_string(path.path().join("name")).unwrap_or_default();
    if name.contains("k10temp") || name.contains("coretemp") {
      let reading = fs::read_to_string(path.path().join("temp1_input")).ok()?;
      return reading.trim().parse::<u32>().ok().map(|value| (value / 1000) as u16);
    }
  }
  None
}

fn parse_temp_line(line: &str) -> Option<(String, u16)> {
  let (prefix, celsius) = line.split_once(" K (=")?;
  let (celsius, _) = celsius.split_once(" C)")?;
  let kelvin = prefix.split_whitespace().last()?;
  kelvin.parse::<u16>().ok()?;
  let name = prefix.strip_suffix(kelvin)?.trim();
  let temperature = celsius.trim().parse::<u16>().ok()?;
  if name.is_empty() || temperature > 125 {
    return None;
  }
  Some((name.to_string(), temperature))
}

pub fn parse_ec_temps(output: &str) -> Vec<(String, u16)> {
  output.lines().filter_map(parse_temp_line).collect()
}

pub fn parse_ec_temp_lines(output: &str) -> Vec<(String, String)> {
  output
    .lines()
    .filter_map(|line| {
      let (name, _) = parse_temp_line(line)?;
      Some((name, line.trim_end().to_string()))
    })
    .collect()
}

pub fn get_temp(output: &str, sensors: &str, selected: &str) -> Option<u16> {
  let readings = parse_ec_temps(output);
  if !selected.is_empty() {
    return readings
      .iter()
      .find(|(name, _)| name == selected)
      .map(|(_, temperature)| *temperature);
  }

  let enabled: Vec<bool> = sensors
    .split_whitespace()
    .map(|value| value.eq_ignore_ascii_case("true"))
    .collect();
  let maximum = readings
    .iter()
    .enumerate()
    .filter(|(index, _)| enabled.get(*index).copied().unwrap_or(enabled.is_empty()))
    .map(|(_, (_, temperature))| *temperature)
    .max();

  if maximum.is_some() || !enabled.is_empty() {
    return maximum;
  }
  #[cfg(target_os = "linux")]
  {
    return get_temp_sys();
  }
  #[cfg(not(target_os = "linux"))]
  {
    None
  }
}

#[cfg(test)]
mod tests {
  use super::{get_temp, parse_ec_temps};

  const OUTPUT: &str = "--sensor name -------- temperature -------- ratio --\n5v Reg 302 K (= 29 C) 16%\nCPU 304 K (= 31 C) N/A\nPECI 306 K (= 33 C) 0%\n";

  #[test]
  fn parses_full_names_and_celsius() {
    assert_eq!(parse_ec_temps(OUTPUT), vec![("5v Reg".to_string(), 29), ("CPU".to_string(), 31), ("PECI".to_string(), 33)]);
  }

  #[test]
  fn selects_exact_sensor_without_silent_fallback() {
    assert_eq!(get_temp(OUTPUT, "", "CPU"), Some(31));
    assert_eq!(get_temp(OUTPUT, "", "PECI"), Some(33));
    assert_eq!(get_temp(OUTPUT, "", "Missing"), None);
  }

  #[test]
  fn respects_existing_highest_selected_mode() {
    assert_eq!(get_temp(OUTPUT, "", ""), Some(33));
    assert_eq!(get_temp(OUTPUT, "true true false", ""), Some(31));
    assert_eq!(get_temp(OUTPUT, "false false false", ""), None);
  }

  #[test]
  fn ignores_invalid_readings() {
    assert_eq!(get_temp("CPU Not powered\nPECI 0 K (= 200 C)\n", "", "CPU"), None);
    assert_eq!(parse_ec_temps("CPU 304 K (= 31 C)\nCPU 0 K (invalid)"), vec![("CPU".to_string(), 31)]);
  }
}
