//! Validated calibration for normalized camera coordinates.
use crate::{Config, Handedness};
pub fn parse(text: &str) -> Result<Config, String> {
    let mut c = Config {
        timeout_ms: 1800,
        ..Config::default()
    };
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, value) = line
            .split_once('=')
            .ok_or_else(|| format!("line {}: expected key=value", index + 1))?;
        let key = key.trim();
        let value = value.trim();
        let number = || {
            value
                .parse::<f32>()
                .map_err(|_| format!("line {}: invalid number", index + 1))
        };
        match key {
            "leading" => {
                c.leading = match value {
                    "left" => Handedness::Left,
                    "right" => Handedness::Right,
                    _ => return Err(format!("line {}: expected left/right", index + 1)),
                }
            }
            "mirror" => {
                c.mirrored = match value {
                    "true" => true,
                    "false" => false,
                    _ => return Err(format!("line {}: expected true/false", index + 1)),
                }
            }
            "left" => c.left = number()?,
            "right" => c.right = number()?,
            "top" => c.top = number()?,
            "bottom" => c.bottom = number()?,
            "smoothing" => c.smoothing = number()?,
            "pinch_on" => c.pinch_on = number()?,
            "pinch_off" => c.pinch_off = number()?,
            "min_confidence" => c.min_confidence = number()?,
            "scroll_threshold" => c.scroll_threshold = number()?,
            "drag_delay_ms" => {
                c.drag_delay_ms = value
                    .parse::<u64>()
                    .map_err(|_| format!("line {}: invalid drag delay", index + 1))?
            }
            "timeout_ms" => {
                c.timeout_ms = value
                    .parse::<u64>()
                    .map_err(|_| format!("line {}: invalid timeout", index + 1))?
            }
            _ => return Err(format!("line {}: unknown key {}", index + 1, key)),
        }
    }
    c.validate().map_err(str::to_owned)?;
    if !(300..=3000).contains(&c.timeout_ms) {
        return Err("timeout_ms must be 300..3000".into());
    }
    Ok(c)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn applies_calibration() {
        let c = parse("leading=left\nmirror=false\nleft=.2\nright=.8\n").unwrap();
        assert_eq!(c.leading, Handedness::Left);
        assert!(!c.mirrored);
        assert_eq!(c.left, 0.2);
        assert_eq!(c.timeout_ms, 1800);
    }
    #[test]
    fn invalid_values_rejected() {
        for text in [
            "right=0\nleft=1",
            "pinch_on=0.2\npinch_off=0.3",
            "timeout_ms=50000",
            "smoothing=NaN",
            "extra=1",
            "leading=foo",
        ] {
            assert!(parse(text).is_err(), "{text}")
        }
    }
}
