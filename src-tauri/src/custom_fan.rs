use std::time::{Duration, SystemTime};

pub const FAN_DUTY_KEEPALIVE: Duration = Duration::from_secs(10);

pub fn should_send_fan_duty(
  last: Option<(u8, SystemTime)>,
  duty: u8,
  force: bool,
  now: SystemTime,
  keepalive: Duration,
) -> bool {
  if force {
    return true;
  }
  match last {
    None => true,
    Some((prev_duty, last_sent)) => {
      if prev_duty != duty {
        return true;
      }
      now
        .duration_since(last_sent)
        .map_or(true, |elapsed| elapsed >= keepalive)
    }
  }
}

pub fn apply_hysteresis(prev_effective_temp: Option<u16>, raw_temp: u16, hysteresis: u16) -> u16 {
  let clamped_hys = hysteresis.min(10);
  match prev_effective_temp {
    None => raw_temp,
    Some(prev) => {
      if raw_temp >= prev || clamped_hys == 0 {
        raw_temp
      } else if prev.saturating_sub(raw_temp) >= clamped_hys {
        raw_temp
      } else {
        prev
      }
    }
  }
}

pub fn calculate_fan_percentage(temp: u16, array: &[u8]) -> Result<u8, String> {
  if array.len() != 13 || array.iter().any(|&speed| speed > 100) {
    return Err("Invalid fan curve: expected 13 values from 0 to 100".to_string());
  }
  if temp >= 90 {
    return Ok(array[12]);
  }
  if temp <= 30 {
    return Ok(array[0]);
  }

  let position = (temp - 30) as usize;
  let index = position / 5;
  let fraction = (position % 5) as f32 / 5.0;
  let start = array[index] as f32;
  let end = array[index + 1] as f32;
  Ok((start + (end - start) * fraction).round().clamp(0.0, 100.0) as u8)
}

#[cfg(test)]
mod tests {
  use super::{apply_hysteresis, calculate_fan_percentage, should_send_fan_duty};
  use std::time::{Duration, SystemTime};

  #[test]
  fn handles_boundaries_without_stopping_at_eighty_five() {
    let curve = [0, 10, 25, 40, 60, 80, 95, 100, 100, 100, 100, 100, 100];
    assert_eq!(calculate_fan_percentage(30, &curve), Ok(0));
    assert_eq!(calculate_fan_percentage(35, &curve), Ok(10));
    assert_eq!(calculate_fan_percentage(36, &curve), Ok(13));
    assert_eq!(calculate_fan_percentage(85, &curve), Ok(100));
    assert_eq!(calculate_fan_percentage(90, &curve), Ok(100));
    assert_eq!(calculate_fan_percentage(95, &curve), Ok(100));

    let mut custom = curve;
    custom[1] = 25;
    assert_eq!(calculate_fan_percentage(35, &custom), Ok(25));
  }

  #[test]
  fn interpolates_descending_curve_without_overflow() {
    let mut curve = [80; 13];
    curve[2] = 40;
    assert_eq!(calculate_fan_percentage(36, &curve), Ok(72));
  }

  #[test]
  fn rejects_malformed_curves_at_any_temperature() {
    assert!(calculate_fan_percentage(90, &[0]).is_err());
    let mut curve = [50; 13];
    curve[5] = 101;
    assert!(calculate_fan_percentage(30, &curve).is_err());
  }

  #[test]
  fn deduplicates_unchanged_fan_duty_within_keepalive() {
    let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
    let keepalive = Duration::from_secs(10);

    assert!(should_send_fan_duty(None, 50, false, start, keepalive));
    assert!(!should_send_fan_duty(
      Some((50, start)),
      50,
      false,
      start + Duration::from_secs(3),
      keepalive
    ));
    assert!(should_send_fan_duty(
      Some((50, start)),
      48,
      false,
      start + Duration::from_secs(1),
      keepalive
    ));
    assert!(should_send_fan_duty(
      Some((50, start)),
      50,
      false,
      start + Duration::from_secs(10),
      keepalive
    ));
    assert!(should_send_fan_duty(
      Some((50, start)),
      50,
      true,
      start + Duration::from_secs(1),
      keepalive
    ));
    assert!(should_send_fan_duty(
      Some((50, start + Duration::from_secs(5))),
      50,
      false,
      start,
      keepalive
    ));
  }

  #[test]
  fn applies_hysteresis_on_cooldown_only() {
    assert_eq!(apply_hysteresis(None, 55, 2), 55);
    assert_eq!(apply_hysteresis(Some(55), 57, 2), 57);
    assert_eq!(apply_hysteresis(Some(55), 54, 2), 55);
    assert_eq!(apply_hysteresis(Some(55), 53, 2), 53);
    assert_eq!(apply_hysteresis(Some(55), 52, 2), 52);
    assert_eq!(apply_hysteresis(Some(55), 54, 0), 54);
  }
}
