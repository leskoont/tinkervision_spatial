//! Narrow, versioned, bounded wire format transported inside SSH.
use crate::{Hand, Handedness};
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub smoothing: f32,
    pub mirrored: bool,
    pub drag_delay_ms: u64,
    pub pinch_on: f32,
    pub pinch_off: f32,
    pub timeout_ms: u64,
}
impl Settings {
    pub fn apply(self, cfg: &mut crate::Config) -> Result<(), &'static str> {
        let mut next = *cfg;
        next.left = self.left;
        next.top = self.top;
        next.right = self.right;
        next.bottom = self.bottom;
        next.smoothing = self.smoothing;
        next.mirrored = self.mirrored;
        next.drag_delay_ms = self.drag_delay_ms;
        next.timeout_ms = self.timeout_ms;
        next.pinch_on = self.pinch_on;
        next.pinch_off = self.pinch_off;
        next.validate()?;
        if self.right - self.left < 0.15
            || self.bottom - self.top < 0.15
            || self.smoothing < 0.05
            || !(200..=2000).contains(&self.timeout_ms)
            || self.pinch_on - self.pinch_off < 0.099999
        {
            return Err("settings range too small");
        }
        *cfg = next;
        Ok(())
    }
}
#[derive(Debug)]
pub struct Frame {
    pub sequence: u64,
    pub captured_ms: u64,
    pub control_generation: u64,
    pub control_requested: bool,
    pub leading: Handedness,
    pub hands: Vec<Hand>,
    pub settings: Option<Settings>,
}
pub fn parse(line: &str) -> Result<Frame, &'static str> {
    if line.len() > 512 {
        return Err("oversized frame");
    }
    let mut p = line.split_whitespace();
    let version = p.next();
    if version != Some("v3")
        && version != Some("v4")
        && version != Some("v5")
        && version != Some("v6")
    {
        return Err("unsupported protocol");
    }
    let sequence = p
        .next()
        .ok_or("missing sequence")?
        .parse::<u64>()
        .map_err(|_| "bad sequence")?;
    let captured_ms = p
        .next()
        .ok_or("missing timestamp")?
        .parse::<u64>()
        .map_err(|_| "bad timestamp")?;
    let control_generation = p
        .next()
        .ok_or("missing generation")?
        .parse::<u64>()
        .map_err(|_| "bad generation")?;
    let control_requested = match p.next() {
        Some("0") => false,
        Some("1") => true,
        _ => return Err("bad control request"),
    };
    let leading = match p.next() {
        Some("left") => Handedness::Left,
        Some("right") => Handedness::Right,
        _ => return Err("bad leading hand"),
    };
    let n = p
        .next()
        .ok_or("missing count")?
        .parse::<usize>()
        .map_err(|_| "bad count")?;
    if n > 2 {
        return Err("too many hands");
    }
    let mut hands = Vec::with_capacity(n);
    for _ in 0..n {
        let side = match p.next() {
            Some("left") => Handedness::Left,
            Some("right") => Handedness::Right,
            _ => return Err("bad handedness"),
        };
        let mut value = || -> Result<f32, &'static str> {
            let f = p
                .next()
                .ok_or("missing value")?
                .parse::<f32>()
                .map_err(|_| "bad number")?;
            if !f.is_finite() || !(0.0..=1.0).contains(&f) {
                return Err("out of bounds");
            }
            Ok(f)
        };
        hands.push(Hand {
            side,
            x: value()?,
            y: value()?,
            pinch: value()?,
            confidence: value()?,
        });
    }
    let settings = if version == Some("v4") || matches!(version, Some("v5" | "v6")) {
        let mut number = || {
            p.next()
                .ok_or("missing setting")?
                .parse::<f32>()
                .map_err(|_| "invalid setting")
        };
        let (left, top, right, bottom, smoothing) =
            (number()?, number()?, number()?, number()?, number()?);
        let mirrored = match p.next() {
            Some("0") => false,
            Some("1") => true,
            _ => return Err("bad mirror"),
        };
        let drag_delay_ms = p
            .next()
            .ok_or("missing drag delay")?
            .parse::<u64>()
            .map_err(|_| "bad drag delay")?;
        let (pinch_on, pinch_off) = if matches!(version, Some("v5" | "v6")) {
            (
                p.next()
                    .ok_or("missing pinch on")?
                    .parse::<f32>()
                    .map_err(|_| "bad pinch on")?,
                p.next()
                    .ok_or("missing pinch off")?
                    .parse::<f32>()
                    .map_err(|_| "bad pinch off")?,
            )
        } else {
            (0.75, 0.45)
        };
        let timeout_ms = if version == Some("v6") {
            p.next()
                .ok_or("missing timeout")?
                .parse::<u64>()
                .map_err(|_| "bad timeout")?
        } else {
            500
        };
        let settings = Settings {
            timeout_ms,
            left,
            top,
            right,
            bottom,
            smoothing,
            mirrored,
            drag_delay_ms,
            pinch_on,
            pinch_off,
        };
        settings.apply(&mut crate::Config::default())?;
        Some(settings)
    } else {
        None
    };
    if p.next().is_some() {
        return Err("extra fields");
    }
    Ok(Frame {
        sequence,
        captured_ms,
        control_generation,
        control_requested,
        leading,
        hands,
        settings,
    })
}
/// Reject delayed or future-dated frames. Clocks must be synchronized.
pub fn timestamp_fresh(captured_ms: u64, now_ms: u64, max_age_ms: u64, max_future_ms: u64) -> bool {
    if captured_ms > now_ms {
        captured_ms - now_ms <= max_future_ms
    } else {
        now_ms - captured_ms <= max_age_ms
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_round_trip_and_validation() {
        let f = parse("v4 1 1000 3 0 right 0 .1 .2 .9 .8 .25 1 700").unwrap();
        let mut cfg = crate::Config::default();
        f.settings.unwrap().apply(&mut cfg).unwrap();
        assert_eq!(cfg.top, 0.2);
        assert_eq!(cfg.bottom, 0.8);
        assert_eq!(cfg.smoothing, 0.25);
        for bad in [
            "v4 1 1000 3 0 right 0 .8 .2 .1 .8 .25 1 700",
            "v4 1 1000 3 0 right 0 .1 .2 .9 .8 NaN 1 700",
            "v4 1 1000 3 0 right 0 .1 .2 .9 .8 .25 2 700",
            "v4 1 1000 3 0 right 0 .1 .2 .9 .8 .25 1 10",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
        let f = parse("v5 1 1000 3 0 right 0 .1 .2 .9 .8 .25 1 700 .8 .4").unwrap();
        let mut cfg = crate::Config::default();
        f.settings.unwrap().apply(&mut cfg).unwrap();
        assert_eq!((cfg.pinch_on, cfg.pinch_off), (0.8, 0.4));
        assert!(parse("v5 1 1000 3 0 right 0 .1 .2 .9 .8 .25 1 700 .7 .65").is_err());
        assert!(parse("v5 1 1000 3 0 right 0 .1 .2 .9 .8 .25 1 700 NaN .4").is_err());
    }
    #[test]
    fn parses_two_hands() {
        let f = parse("v3 23 1000 4 1 left 2 right .2 .4 .8 .9 left .4 .5 .1 .8").unwrap();
        assert_eq!(f.sequence, 23);
        assert_eq!(f.hands.len(), 2);
        assert!(f.control_requested);
        assert_eq!(f.leading, Handedness::Left);
    }
    #[test]
    fn timestamp_boundaries_fail_closed() {
        assert!(timestamp_fresh(10_000, 12_000, 2_000, 1_000));
        assert!(!timestamp_fresh(9_999, 12_000, 2_000, 1_000));
        assert!(timestamp_fresh(13_000, 12_000, 2_000, 1_000));
        assert!(!timestamp_fresh(13_001, 12_000, 2_000, 1_000));
    }
    #[test]
    fn rejects_invalid() {
        for s in [
            "v1 1 0",
            "v3 1 1000 0 0 left 3",
            "v3 2 1000 0 0 left 1 left NaN 0 0 .9",
            "v3 3 1000 0 0 left 1 right 1.1 0 0 1",
            "v3 2 1000 0 0 left 0 extra",
        ] {
            assert!(parse(s).is_err(), "{s}")
        }
    }
}
