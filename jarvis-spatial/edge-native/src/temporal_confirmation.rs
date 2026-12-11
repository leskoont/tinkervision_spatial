//! Confirmation of new observations on distinct source frames, without NN calls.
#[derive(Clone, Copy)]
pub struct Candidate {
    pub wrist: [f32; 2],
    pub right: bool,
}
struct Pending {
    wrist: [f32; 2],
    right: bool,
    first: f64,
    last: f64,
    hits: u8,
}
#[derive(Default)]
pub struct Confirmer {
    pending: Vec<Pending>,
    last_frame: Option<u64>,
}
impl Confirmer {
    pub fn observe(
        &mut self,
        frame: u64,
        time: f64,
        candidates: &[Option<Candidate>],
    ) -> Vec<bool> {
        let mut confirmed = vec![false; candidates.len()];
        if self.last_frame == Some(frame) {
            return confirmed;
        }
        self.last_frame = Some(frame);
        let mut used = vec![false; self.pending.len()];
        let mut next = Vec::new();
        for (slot, candidate) in candidates.iter().enumerate() {
            let Some(c) = candidate else { continue };
            if !time.is_finite() || !c.wrist.iter().all(|x| x.is_finite()) {
                continue;
            }
            let distance =
                |p: &Pending| (p.wrist[0] - c.wrist[0]).powi(2) + (p.wrist[1] - c.wrist[1]).powi(2);
            let found = self
                .pending
                .iter()
                .enumerate()
                .filter(|(i, p)| {
                    !used[*i]
                        && p.right == c.right
                        && time >= p.last
                        && time - p.last <= 0.15
                        && distance(p) < 0.08f32.powi(2)
                })
                .min_by(|(_, a), (_, b)| distance(a).total_cmp(&distance(b)))
                .map(|(i, _)| i);
            let (first, hits) = if let Some(i) = found {
                used[i] = true;
                (
                    self.pending[i].first,
                    self.pending[i].hits.saturating_add(1),
                )
            } else {
                (time, 1)
            };
            confirmed[slot] = hits >= 3 && time - first >= 0.06;
            next.push(Pending {
                wrist: c.wrist,
                right: c.right,
                first,
                last: time,
                hits,
            });
        }
        self.pending = next;
        confirmed
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn c(x: f32) -> Option<Candidate> {
        Some(Candidate {
            wrist: [x, 0.5],
            right: true,
        })
    }
    #[test]
    fn new_hand_needs_three_distinct_source_frames_and_elapsed_time() {
        let mut f = Confirmer::default();
        assert_eq!(f.observe(1, 0., &[c(0.3)]), [false]);
        assert_eq!(f.observe(1, 0.04, &[c(0.3)]), [false]);
        assert_eq!(f.observe(2, 0.04, &[c(0.31)]), [false]);
        assert_eq!(f.observe(3, 0.08, &[c(0.32)]), [true]);
    }
    #[test]
    fn vanished_or_discontinuous_proposals_restart_confirmation() {
        let mut f = Confirmer::default();
        f.observe(1, 0., &[c(0.3)]);
        f.observe(2, 0.04, &[c(0.3)]);
        f.observe(3, 0.08, &[]);
        assert_eq!(f.observe(4, 0.12, &[c(0.3)]), [false]);
        assert_eq!(f.observe(5, 0.4, &[c(0.3)]), [false]);
        assert_eq!(f.observe(6, 0.44, &[c(0.7)]), [false]);
    }
    #[test]
    fn two_candidates_cannot_share_one_pending_history() {
        let mut f = Confirmer::default();
        f.observe(1, 0., &[c(0.3)]);
        f.observe(2, 0.04, &[c(0.3)]);
        assert_eq!(f.observe(3, 0.08, &[c(0.3), c(0.31)]), [true, false]);
    }
    #[test]
    fn confirmation_survives_reordering_of_two_hands() {
        let left = Some(Candidate {
            wrist: [0.8, 0.5],
            right: false,
        });
        let mut f = Confirmer::default();
        f.observe(1, 0., &[c(0.3), left]);
        f.observe(2, 0.04, &[left, c(0.3)]);
        assert_eq!(f.observe(3, 0.08, &[c(0.3), left]), [true, true]);
    }
    #[test]
    fn rapidly_repeated_detections_do_not_meet_the_temporal_requirement() {
        let mut f = Confirmer::default();
        f.observe(1, 0., &[c(0.3)]);
        f.observe(2, 0.001, &[c(0.3)]);
        assert_eq!(f.observe(3, 0.002, &[c(0.3)]), [false]);
    }
}
