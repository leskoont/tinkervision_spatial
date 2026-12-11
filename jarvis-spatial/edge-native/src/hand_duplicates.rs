use serde_json::Value;
fn same_geometry(a: &Value, b: &Value) -> bool {
    let Some(side) = a["side"].as_str() else {
        return false;
    };
    if b["side"].as_str() != Some(side) {
        return false;
    }
    let points = |hand: &Value| -> Option<Vec<[f64; 2]>> {
        let p = hand["landmarks"].as_array()?;
        if p.len() != 21 {
            return None;
        }
        p.iter()
            .map(|v| Some([v[0].as_f64()? * 640., v[1].as_f64()? * 480.]))
            .collect()
    };
    let (Some(a), Some(b)) = (points(a), points(b)) else {
        return false;
    };
    let distance = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
    let scale = distance(a[0], a[9]).max(distance(b[0], b[9]));
    let wrist = distance(a[0], b[0]);
    if scale < 8. || wrist > 0.4 * scale {
        return false;
    }
    // An edge-on palm can have ambiguous wrist/MCP coordinates while both
    // predictions share all four non-thumb distal segments. Require both
    // endpoints of every segment; matching fingertips alone is insufficient.
    if [7, 8, 11, 12, 15, 16, 19, 20]
        .iter()
        .all(|&j| distance(a[j], b[j]) < 0.1 * scale)
    {
        return true;
    }
    let palm_error = ([0, 5, 9, 13, 17]
        .iter()
        .map(|&j| distance(a[j], b[j]).powi(2))
        .sum::<f64>()
        / 5.)
        .sqrt();
    let coincident_palm = wrist < 0.15 * scale && palm_error < 0.15 * scale;
    if !coincident_palm
        && [4, 8, 12, 16, 20]
            .iter()
            .filter(|&&j| distance(a[j], b[j]) < 0.15 * scale)
            .count()
            < 4
    {
        return false;
    }
    let bounds = |p: &[[f64; 2]]| {
        let mut r = [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ];
        for j in [0, 5, 9, 13, 17] {
            r[0] = r[0].min(p[j][0]);
            r[1] = r[1].min(p[j][1]);
            r[2] = r[2].max(p[j][0]);
            r[3] = r[3].max(p[j][1]);
        }
        r
    };
    let (a, b) = (bounds(&a), bounds(&b));
    let area = |r: [f64; 4]| (r[2] - r[0]) * (r[3] - r[1]);
    let intersection =
        (a[2].min(b[2]) - a[0].max(b[0])).max(0.) * (a[3].min(b[3]) - a[1].max(b[1])).max(0.);
    intersection > (if coincident_palm { 0.8 } else { 0.5 }) * area(a).min(area(b))
}

// Output-only suppression; leave observations, verification and tracker state
// intact. Prefer the older ID when both observations describe the same hand.
pub fn suppress(mut hands: Vec<Value>) -> Vec<Value> {
    if hands.len() == 2 && same_geometry(&hands[0], &hands[1]) {
        let keep = if hands[0]["track_id"].as_u64() <= hands[1]["track_id"].as_u64() {
            0
        } else {
            1
        };
        hands.remove(1 - keep);
    }
    hands
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pair() -> Vec<Value> {
        serde_json::from_str(include_str!("../native/tests/duplicate_pair.json")).unwrap()
    }
    #[test]
    fn synthetic_duplicate_keeps_established_identity_in_either_order() {
        let p = pair();
        let id = p[0]["track_id"].clone();
        assert_eq!(suppress(p.clone())[0]["track_id"], id);
        assert_eq!(suppress(p.into_iter().rev().collect())[0]["track_id"], id);
    }
    #[test]
    fn opposite_sides_are_preserved_even_when_projected_on_each_other() {
        let mut p = pair();
        p[1]["side"] = Value::from("right");
        assert_eq!(suppress(p).len(), 2);
    }
    #[test]
    fn separate_same_side_palms_are_preserved() {
        let mut p = pair();
        for point in p[1]["landmarks"].as_array_mut().unwrap() {
            point[0] = Value::from(point[0].as_f64().unwrap() + 0.5);
        }
        assert_eq!(suppress(p).len(), 2);
    }
    #[test]
    fn nearby_palms_with_distinct_fingertips_are_preserved() {
        let mut p = pair();
        for j in [4, 8, 12, 16, 20] {
            p[1]["landmarks"][j][0] = Value::from(p[1]["landmarks"][j][0].as_f64().unwrap() + 0.15);
        }
        assert_eq!(suppress(p).len(), 2);
    }
    #[test]
    fn synthetic_coincident_palm_duplicate_is_suppressed() {
        let p = serde_json::from_str(include_str!("../native/tests/duplicate_palm.json")).unwrap();
        assert_eq!(suppress(p).len(), 1);
    }
    #[test]
    fn synthetic_edge_on_duplicate_keeps_older_identity() {
        let p: Vec<Value> =
            serde_json::from_str(include_str!("../native/tests/duplicate_distal.json")).unwrap();
        assert_eq!(suppress(p.clone())[0]["track_id"], 9);
        assert_eq!(suppress(p.into_iter().rev().collect())[0]["track_id"], 9);
    }
    #[test]
    fn matching_tips_without_matching_distal_segments_is_insufficient() {
        let mut p: Vec<Value> =
            serde_json::from_str(include_str!("../native/tests/duplicate_distal.json")).unwrap();
        p[1]["landmarks"][7][0] = Value::from(p[1]["landmarks"][7][0].as_f64().unwrap() + 0.15);
        assert_eq!(suppress(p).len(), 2);
    }
}
