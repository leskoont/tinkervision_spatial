//! Device-independent spatial mouse logic. Inputs are normalized camera coordinates.

pub mod calibration;
pub mod events;
pub mod protocol;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handedness {
    Left,
    Right,
}
#[derive(Clone, Copy, Debug)]
pub struct Hand {
    pub side: Handedness,
    pub x: f32,
    pub y: f32,
    pub pinch: f32,
    pub confidence: f32,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Move { x: f32, y: f32 },
    ButtonDown,
    ButtonUp,
    Scroll(i32),
}
#[derive(Clone, Copy, Debug)]
pub struct Config {
    pub leading: Handedness,
    pub mirrored: bool,
    pub smoothing: f32,
    pub pinch_on: f32,
    pub pinch_off: f32,
    pub min_confidence: f32,
    pub scroll_threshold: f32,
    pub timeout_ms: u64,
    pub drag_delay_ms: u64,
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            leading: Handedness::Right,
            mirrored: true,
            smoothing: 0.35,
            pinch_on: 0.75,
            pinch_off: 0.45,
            min_confidence: 0.6,
            scroll_threshold: 0.06,
            timeout_ms: 300,
            drag_delay_ms: 700,
            left: 0.1,
            top: 0.1,
            right: 0.9,
            bottom: 0.9,
        }
    }
}
impl Config {
    pub fn validate(&self) -> Result<(), &'static str> {
        if ![
            self.smoothing,
            self.pinch_on,
            self.pinch_off,
            self.min_confidence,
            self.scroll_threshold,
            self.left,
            self.top,
            self.right,
            self.bottom,
        ]
        .iter()
        .all(|v| v.is_finite())
        {
            return Err("non-finite configuration");
        }
        if !(0.0..=1.0).contains(&self.smoothing)
            || !(0.0..=1.0).contains(&self.min_confidence)
            || self.pinch_off < 0.0
            || self.pinch_on > 1.0
            || self.pinch_off >= self.pinch_on
            || self.scroll_threshold <= 0.0
            || self.left < 0.0
            || self.top < 0.0
            || self.right > 1.0
            || self.bottom > 1.0
            || self.left >= self.right
            || self.top >= self.bottom
            || self.timeout_ms == 0
            || !(150..=2000).contains(&self.drag_delay_ms)
        {
            return Err("invalid configuration");
        }
        Ok(())
    }
}
pub struct Controller {
    config: Config,
    enabled: bool,
    pressed: bool,
    pressed_at: Option<u64>,
    pinch_ready: bool,
    last_ms: Option<u64>,
    position: Option<(f32, f32)>,
    target: Option<(f32, f32)>,
    motion_ms: Option<u64>,
    scroll_y: Option<f32>,
    missing_since: Option<u64>,
}
impl Controller {
    pub fn new(config: Config) -> Result<Self, &'static str> {
        config.validate()?;
        Ok(Self {
            config,
            enabled: false,
            pressed: false,
            pressed_at: None,
            pinch_ready: false,
            last_ms: None,
            position: None,
            target: None,
            motion_ms: None,
            scroll_y: None,
            missing_since: None,
        })
    }
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }
    pub fn set_enabled(&mut self, enabled: bool) -> Vec<Action> {
        if !enabled {
            self.reset()
        } else {
            self.enabled = true;
            vec![]
        }
    }
    /// Call periodically using a monotonic clock, even when no frames arrive.
    pub fn tick(&mut self, now_ms: u64) -> Vec<Action> {
        if self
            .last_ms
            .is_some_and(|last| now_ms < last || now_ms - last >= self.config.timeout_ms)
        {
            self.reset()
        } else if self.enabled && self.target.is_some() {
            let before = self.position;
            self.advance_motion(now_ms);
            if self.position != before {
                if let Some((x, y)) = self.position {
                    return vec![Action::Move { x, y }];
                }
            }
            vec![]
        } else {
            vec![]
        }
    }
    fn advance_motion(&mut self, now_ms: u64) {
        let elapsed = self
            .motion_ms
            .map(|t| now_ms.saturating_sub(t))
            .unwrap_or(0);
        self.motion_ms = Some(now_ms);
        if let Some((tx, ty)) = self.target {
            self.position = Some(match self.position {
                Some((x, y)) => {
                    let a = if self.config.smoothing == 1.0 {
                        1.0
                    } else {
                        1.0 - (1.0 - self.config.smoothing)
                            .powf((elapsed as f32 / 50.0).clamp(0.0, 5.0))
                    };
                    (x + a * (tx - x), y + a * (ty - y))
                }
                None => (tx, ty),
            });
        }
    }
    /// Fail closed on invalid, ambiguous, or missing leading-hand data.
    pub fn frame(&mut self, now_ms: u64, hands: &[Hand]) -> Vec<Action> {
        if !self.enabled {
            return vec![];
        }
        if self
            .last_ms
            .is_some_and(|last| now_ms < last || now_ms - last >= self.config.timeout_ms)
        {
            return self.reset();
        }
        self.last_ms = Some(now_ms);
        let min_confidence = self.config.min_confidence;
        let valid = |h: &&Hand| {
            [h.x, h.y, h.pinch, h.confidence]
                .iter()
                .all(|v| v.is_finite() && (0.0..=1.0).contains(v))
                && h.confidence >= min_confidence
        };
        let mut leading = hands
            .iter()
            .filter(valid)
            .filter(|h| h.side == self.config.leading);
        let hand = match (leading.next(), leading.next()) {
            (Some(h), None) => {
                self.missing_since = None;
                h
            }
            (None, None) => {
                let since = *self.missing_since.get_or_insert(now_ms);
                if now_ms.saturating_sub(since) > 400 {
                    return self.reset();
                }
                self.target = None;
                self.motion_ms = Some(now_ms);
                self.pinch_ready = false;
                self.pressed_at = None;
                self.scroll_y = None;
                return if std::mem::replace(&mut self.pressed, false) {
                    vec![Action::ButtonUp]
                } else {
                    vec![]
                };
            }
            _ => return self.reset(),
        };
        let mut x =
            ((hand.x - self.config.left) / (self.config.right - self.config.left)).clamp(0.0, 1.0);
        let y =
            ((hand.y - self.config.top) / (self.config.bottom - self.config.top)).clamp(0.0, 1.0);
        if self.config.mirrored {
            x = 1.0 - x;
        }
        // Freeze while fingers approach and briefly after press; a sustained
        // pinch becomes a drag. Release is performed at the frozen position.
        let closing =
            !self.pressed && hand.pinch >= (self.config.pinch_on + self.config.pinch_off) / 2.0;
        let releasing = self.pressed && hand.pinch <= self.config.pinch_off;
        let before_drag = self.pressed
            && self
                .pressed_at
                .is_some_and(|t| now_ms.saturating_sub(t) < self.config.drag_delay_ms);
        let (x, y) = if let Some((px, py)) = self.position {
            if closing || releasing || before_drag {
                (px, py)
            } else {
                (x, y)
            }
        } else {
            (x, y)
        };
        self.target = Some((x, y));
        self.advance_motion(now_ms);
        let (x, y) = self.position.unwrap_or((x, y));
        let mut actions = vec![Action::Move { x, y }];
        if !self.pressed && hand.pinch <= self.config.pinch_off {
            self.pinch_ready = true;
        }
        if self.pinch_ready && !self.pressed && hand.pinch >= self.config.pinch_on {
            self.pressed = true;
            self.pressed_at = Some(now_ms);
            actions.push(Action::ButtonDown);
        } else if self.pressed && hand.pinch <= self.config.pinch_off {
            self.pressed = false;
            self.pressed_at = None;
            actions.push(Action::ButtonUp);
        }
        let mut other = hands
            .iter()
            .filter(valid)
            .filter(|h| h.side != self.config.leading);
        if let (Some(h), None) = (other.next(), other.next()) {
            if let Some(old) = self.scroll_y {
                let delta = h.y - old;
                if delta.abs() >= self.config.scroll_threshold {
                    actions.push(Action::Scroll(if delta < 0.0 { 1 } else { -1 }));
                    self.scroll_y = Some(h.y);
                }
            } else {
                self.scroll_y = Some(h.y);
            }
        } else {
            self.scroll_y = None;
        }
        actions
    }
    /// Disable control and release any held button, including on disconnect or shutdown.
    pub fn reset(&mut self) -> Vec<Action> {
        self.enabled = false;
        self.pinch_ready = false;
        self.pressed_at = None;
        self.last_ms = None;
        self.position = None;
        self.target = None;
        self.motion_ms = None;
        self.scroll_y = None;
        self.missing_since = None;
        if std::mem::replace(&mut self.pressed, false) {
            vec![Action::ButtonUp]
        } else {
            vec![]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn hand(side: Handedness, y: f32, pinch: f32) -> Hand {
        Hand {
            side,
            x: 0.5,
            y,
            pinch,
            confidence: 0.9,
        }
    }
    #[test]
    fn pinch_hysteresis_and_timeout_release() {
        let mut c = Controller::new(Config::default()).unwrap();
        c.set_enabled(true);
        c.frame(0, &[hand(Handedness::Right, 0.5, 0.0)]);
        assert!(c
            .frame(1, &[hand(Handedness::Right, 0.5, 0.8)])
            .contains(&Action::ButtonDown));
        assert!(!c
            .frame(2, &[hand(Handedness::Right, 0.5, 0.6)])
            .contains(&Action::ButtonUp));
        assert_eq!(c.tick(303), vec![Action::ButtonUp]);
        assert!(c
            .frame(304, &[hand(Handedness::Right, 0.5, 0.8)])
            .is_empty());
    }
    #[test]
    fn missing_or_ambiguous_hand_releases() {
        let mut c = Controller::new(Config::default()).unwrap();
        c.set_enabled(true);
        c.frame(0, &[hand(Handedness::Right, 0.5, 0.0)]);
        c.frame(1, &[hand(Handedness::Right, 0.5, 0.8)]);
        assert_eq!(c.frame(2, &[]), vec![Action::ButtonUp]);
        c.set_enabled(true);
        c.frame(3, &[hand(Handedness::Right, 0.5, 0.0)]);
        c.frame(4, &[hand(Handedness::Right, 0.5, 0.8)]);
        assert_eq!(
            c.frame(
                5,
                &[
                    hand(Handedness::Right, 0.5, 0.8),
                    hand(Handedness::Right, 0.4, 0.8)
                ]
            ),
            vec![Action::ButtonUp]
        );
    }
    #[test]
    fn held_pinch_when_enabling_does_not_click_until_released() {
        let mut c = Controller::new(Config::default()).unwrap();
        c.set_enabled(true);
        assert!(!c
            .frame(0, &[hand(Handedness::Right, 0.5, 0.9)])
            .contains(&Action::ButtonDown));
        assert!(!c
            .frame(1, &[hand(Handedness::Right, 0.5, 0.0)])
            .contains(&Action::ButtonDown));
        assert!(c
            .frame(2, &[hand(Handedness::Right, 0.5, 0.9)])
            .contains(&Action::ButtonDown));
    }
    #[test]
    fn pinch_locks_cursor_then_allows_drag_and_freezes_release() {
        let mut cfg = Config::default();
        cfg.timeout_ms = 1800;
        cfg.smoothing = 1.0;
        cfg.mirrored = false;
        let mut c = Controller::new(cfg).unwrap();
        c.set_enabled(true);
        let mut h = hand(Handedness::Right, 0.5, 0.0);
        let first = c.frame(0, &[h]);
        let start = match first[0] {
            Action::Move { x, y } => (x, y),
            _ => panic!("expected move"),
        };
        h.x = 0.8;
        h.pinch = 0.65;
        assert_eq!(
            c.frame(100, &[h])[0],
            Action::Move {
                x: start.0,
                y: start.1
            }
        );
        h.pinch = 0.9;
        let press = c.frame(200, &[h]);
        assert_eq!(
            press[0],
            Action::Move {
                x: start.0,
                y: start.1
            }
        );
        assert!(press.contains(&Action::ButtonDown));
        h.x = 0.9;
        assert_eq!(
            c.frame(600, &[h])[0],
            Action::Move {
                x: start.0,
                y: start.1
            }
        );
        let drag = c.frame(901, &[h]);
        assert_ne!(
            drag[0],
            Action::Move {
                x: start.0,
                y: start.1
            }
        );
        let last = drag[0];
        h.x = 0.2;
        h.pinch = 0.0;
        let release = c.frame(1000, &[h]);
        assert_eq!(release[0], last);
        assert!(release.contains(&Action::ButtonUp));
    }
    #[test]
    fn transient_missing_hand_releases_and_requires_neutral() {
        let mut c = Controller::new(Config {
            timeout_ms: 1800,
            ..Config::default()
        })
        .unwrap();
        c.set_enabled(true);
        c.frame(0, &[hand(Handedness::Right, 0.5, 0.0)]);
        c.frame(1, &[hand(Handedness::Right, 0.5, 0.9)]);
        assert_eq!(c.frame(2, &[]), vec![Action::ButtonUp]);
        assert!(c.is_enabled());
        assert!(!c
            .frame(3, &[hand(Handedness::Right, 0.5, 0.9)])
            .contains(&Action::ButtonDown));
        c.frame(4, &[hand(Handedness::Right, 0.5, 0.0)]);
        assert!(c
            .frame(5, &[hand(Handedness::Right, 0.5, 0.9)])
            .contains(&Action::ButtonDown));
        c.frame(6, &[]);
        c.frame(407, &[]);
        assert!(!c.is_enabled());
    }
    #[test]
    fn second_hand_scrolls() {
        let mut c = Controller::new(Config::default()).unwrap();
        c.set_enabled(true);
        c.frame(
            0,
            &[
                hand(Handedness::Right, 0.5, 0.0),
                hand(Handedness::Left, 0.5, 0.0),
            ],
        );
        assert!(c
            .frame(
                1,
                &[
                    hand(Handedness::Right, 0.5, 0.0),
                    hand(Handedness::Left, 0.3, 0.0)
                ]
            )
            .contains(&Action::Scroll(1)));
    }
    #[test]
    fn smoothing_reduces_steps_and_is_independent_of_frame_rate() {
        let config = Config {
            mirrored: false,
            smoothing: 0.25,
            ..Config::default()
        };
        let mut fast = Controller::new(config).unwrap();
        let mut slow = Controller::new(config).unwrap();
        let mut h = hand(Handedness::Right, 0.5, 0.0);
        for c in [&mut fast, &mut slow] {
            c.set_enabled(true);
            c.frame(0, &[h]);
        }
        h.x = 0.7;
        fast.frame(50, &[h]);
        let a = fast.frame(100, &[h]);
        let b = slow.frame(100, &[h]);
        match (a[0], b[0]) {
            (Action::Move { x: ax, .. }, Action::Move { x: bx, .. }) => {
                assert!(ax > 0.5 && ax < 0.75);
                assert!((ax - bx).abs() < 0.00001);
            }
            _ => panic!("expected moves"),
        }
    }
    #[test]
    fn cursor_moves_between_frames_and_stops_immediately_on_loss() {
        let mut c = Controller::new(Config {
            mirrored: false,
            smoothing: 0.25,
            ..Config::default()
        })
        .unwrap();
        c.set_enabled(true);
        let mut h = hand(Handedness::Right, 0.5, 0.0);
        c.frame(0, &[h]);
        h.x = 0.7;
        c.frame(50, &[h]);
        let a = c.tick(60);
        let b = c.tick(70);
        match (a[0], b[0]) {
            (Action::Move { x: a, .. }, Action::Move { x: b, .. }) => assert!(b > a && b < 0.75),
            _ => panic!("expected intermediate movement"),
        }
        c.frame(80, &[]);
        assert!(c.tick(90).is_empty());
        c.reset();
        assert!(c.tick(100).is_empty());
    }
    #[test]
    fn safety_deadline_releases_held_button_at_500_ms() {
        let mut c = Controller::new(Config {
            timeout_ms: 500,
            ..Config::default()
        })
        .unwrap();
        c.set_enabled(true);
        c.frame(0, &[hand(Handedness::Right, 0.5, 0.)]);
        assert!(c
            .frame(10, &[hand(Handedness::Right, 0.5, 0.9)])
            .contains(&Action::ButtonDown));
        c.tick(509);
        assert!(c.is_enabled());
        assert_eq!(c.tick(510), vec![Action::ButtonUp]);
        assert!(!c.is_enabled());
        assert!(c
            .frame(520, &[hand(Handedness::Right, 0.5, 0.9)])
            .is_empty());
    }
    #[test]
    fn rejects_invalid_settings_and_nan() {
        let mut cfg = Config::default();
        cfg.right = cfg.left;
        assert!(Controller::new(cfg).is_err());
        let mut c = Controller::new(Config::default()).unwrap();
        c.set_enabled(true);
        let mut h = hand(Handedness::Right, 0.5, 0.8);
        c.frame(0, &[hand(Handedness::Right, 0.5, 0.0)]);
        c.frame(1, &[h]);
        h.x = f32::NAN;
        assert_eq!(c.frame(2, &[h]), vec![Action::ButtonUp]);
    }
}
