// A trained XY display correction must not change the existing track identity
// coordinate system. Optional fifth output is the original XYZ tensor.
pub fn split(outputs: &[Vec<f32>]) -> (&[f32], &[f32]) {
    assert!(
        outputs.len() == 4 || outputs.len() == 5,
        "expected original4 or residual5 outputs"
    );
    assert_eq!(outputs[0].len(), 63);
    let tracking = if outputs.len() == 5 {
        assert_eq!(outputs[4].len(), 63);
        &outputs[4]
    } else {
        &outputs[0]
    };
    (tracking, &outputs[0])
}

pub fn frame_time(captured_at: f64, processing_time: f64) -> f64 {
    if captured_at.is_finite() && captured_at > 0. {
        captured_at
    } else {
        processing_time
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn capture_clock_does_not_depend_on_processing_duration() {
        assert_eq!(frame_time(10., 10.02), frame_time(10., 10.2));
        assert_eq!(frame_time(0., 12.), 12.);
        assert_eq!(frame_time(f64::NAN, 12.), 12.);
    }
    #[test]
    fn legacy_uses_same_coordinates_for_tracking_and_display() {
        let outputs = vec![vec![1.; 63], vec![0.9], vec![1.], vec![2.; 63]];
        let (tracking, display) = split(&outputs);
        assert_eq!(tracking, display);
        assert_eq!(tracking.as_ptr(), display.as_ptr());
    }
    #[test]
    fn corrected_display_does_not_move_the_tracking_wrist() {
        let outputs = vec![
            vec![12.; 63],
            vec![0.9],
            vec![1.],
            vec![2.; 63],
            vec![8.; 63],
        ];
        let (tracking, display) = split(&outputs);
        assert_eq!(tracking[0], 8.);
        assert_eq!(display[0], 12.);
        assert_eq!(outputs[1][0], 0.9);
    }
    #[test]
    #[should_panic]
    fn feature_tap_is_not_a_tracking_head() {
        split(&[
            vec![0.; 63],
            vec![0.9],
            vec![1.],
            vec![0.; 63],
            vec![0.; 1152],
        ]);
    }
}
