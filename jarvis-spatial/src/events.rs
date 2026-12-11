//! Offline replay has no Windows API, SSH, sleep, or input executor.
use crate::{protocol, Action, Config, Controller};
use std::io::{self, BufRead, Read};
#[derive(Default, Debug)]
pub struct Summary {
    pub frames: usize,
    pub moves: usize,
    pub presses: usize,
    pub releases: usize,
    pub scrolls: usize,
}
impl Summary {
    fn actions(&mut self, actions: Vec<Action>) {
        for a in actions {
            match a {
                Action::Move { .. } => self.moves += 1,
                Action::ButtonDown => self.presses += 1,
                Action::ButtonUp => self.releases += 1,
                Action::Scroll(_) => self.scrolls += 1,
            }
        }
    }
}
pub fn replay<R: BufRead>(mut input: R, mut cfg: Config) -> io::Result<Summary> {
    let bad = |s: &str| io::Error::new(io::ErrorKind::InvalidData, s);
    let mut header = String::new();
    input.by_ref().take(64).read_line(&mut header)?;
    if header.trim_end() != "JARVIS_EVENTS_V1" {
        return Err(bad("unsupported recording"));
    }
    let mut c = Controller::new(cfg).map_err(bad)?;
    let mut stats = Summary::default();
    let mut last = 0;
    let mut generation = None;
    let mut bytes = header.len();
    loop {
        let mut line = String::new();
        let n = input.by_ref().take(1025).read_line(&mut line)?;
        if n == 0 {
            break;
        }
        bytes += n;
        if n > 1024 || bytes > 16 * 1024 * 1024 {
            return Err(bad("recording limit exceeded"));
        }
        let (t, wire) = line
            .trim_end()
            .split_once('\t')
            .ok_or_else(|| bad("missing timestamp"))?;
        let t = t.parse::<u64>().map_err(|_| bad("bad timestamp"))?;
        if t < last || t - last > 60_000 {
            return Err(bad("invalid recording time gap"));
        }
        let frame = protocol::parse(wire).map_err(bad)?;
        let mut tick = last.saturating_add(10);
        while tick < t {
            stats.actions(c.tick(tick));
            tick += 10;
        }
        if generation != Some(frame.control_generation) {
            stats.actions(c.reset());
            cfg.leading = frame.leading;
            if let Some(settings) = frame.settings {
                settings.apply(&mut cfg).map_err(bad)?;
            }
            c = Controller::new(cfg).map_err(bad)?;
            if generation.is_some() && frame.control_requested {
                c.set_enabled(true);
            }
            generation = Some(frame.control_generation);
        }
        if !frame.control_requested {
            stats.actions(c.reset());
        }
        stats.actions(c.frame(t, &frame.hands));
        stats.actions(c.tick(t));
        stats.frames += 1;
        last = t;
    }
    stats.actions(c.tick(last.saturating_add(cfg.timeout_ms)));
    stats.actions(c.reset());
    Ok(stats)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replay_releases_on_gap_and_never_autorearms() {
        let data="JARVIS_EVENTS_V1\n0\tv3 0 0 0 0 right 0\n10\tv3 1 10 1 1 right 1 right .5 .5 0 .9\n20\tv3 2 20 1 1 right 1 right .5 .5 .9 .9\n600\tv3 3 600 1 1 right 1 right .5 .5 .9 .9\n";
        let stats = replay(
            data.as_bytes(),
            Config {
                timeout_ms: 500,
                ..Config::default()
            },
        )
        .unwrap();
        assert_eq!(stats.presses, 1);
        assert_eq!(stats.releases, 1);
    }
    #[test]
    fn rejects_invalid_input() {
        assert!(replay("bad\n".as_bytes(), Config::default()).is_err());
        assert!(replay(
            "JARVIS_EVENTS_V1\n1\tinvalid\n".as_bytes(),
            Config::default()
        )
        .is_err());
    }
}
