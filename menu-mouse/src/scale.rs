//! The game keeps the cursor in whole pixels and drops fractions, so they are
//! saved here until they add up. Without this, slow movements would be lost.

pub fn scale(remainder: &mut f32, delta: f32, sensitivity: f32) -> f32 {
    let total = *remainder + delta * sensitivity;
    let whole = total.trunc();
    *remainder = total - whole;
    whole
}

#[cfg(test)]
mod tests {
    use super::scale;

    fn moved(deltas: &[f32], sensitivity: f32) -> f32 {
        let mut remainder = 0.0;
        deltas.iter().map(|&d| scale(&mut remainder, d, sensitivity)).sum()
    }

    #[test]
    fn slow_movement_adds_up_in_both_directions() {
        assert_eq!(moved(&[1.0; 8], 0.25), 2.0);
        assert_eq!(moved(&[-1.0; 8], 0.25), -2.0);
    }

    #[test]
    fn there_and_back_ends_where_it_started() {
        assert_eq!(moved(&[3.0, 3.0, -3.0, -3.0], 0.5), 0.0);
    }

    #[test]
    fn one_leaves_movement_unchanged() {
        assert_eq!(moved(&[7.0, -2.0, 1.0], 1.0), 6.0);
    }
}
