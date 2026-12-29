//! The arithmetic of a free camera: which way it looks, and where on the screen
//! a place in the level is.

type Vector = [f32; 3];

/// Forward, right and up for a pitch and yaw in degrees. In the game's
/// coordinates z is up, and turning right raises the yaw.
pub fn axes(pitch: f32, yaw: f32) -> [Vector; 3] {
    let (sp, cp) = pitch.to_radians().sin_cos();
    let (sy, cy) = yaw.to_radians().sin_cos();
    [[cp * cy, cp * sy, sp], [-sy, cy, 0.0], [-sp * cy, -sp * sy, cp]]
}

/// `from` moved by so much along each of the three directions.
pub fn moved(from: Vector, axes: [Vector; 3], by: Vector) -> Vector {
    std::array::from_fn(|i| from[i] + axes[0][i] * by[0] + axes[1][i] * by[1] + axes[2][i] * by[2])
}

fn dot(a: Vector, b: Vector) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The pixel where `point` is seen, or None when it is behind. `fov` is the
/// degrees seen from side to side on a 4:3 screen; a wider one sees more to the
/// sides, not less above and below.
pub fn on_screen(eye: Vector, pitch: f32, yaw: f32, fov: f32, size: (u32, u32), point: Vector) -> Option<(i32, i32)> {
    let [forward, right, up] = axes(pitch, yaw);
    let away = std::array::from_fn(|i| point[i] - eye[i]);
    let ahead = dot(away, forward);
    if ahead < 1.0 {
        return None;
    }
    let (w, h) = (size.0 as f32, size.1 as f32);
    let focal = h / 2.0 / ((fov.to_radians() / 2.0).tan() * 0.75);
    let x = w / 2.0 + focal * dot(away, right) / ahead;
    let y = h / 2.0 - focal * dot(away, up) / ahead;
    Some((x.round() as i32, y.round() as i32))
}

/// Whether the line from `from` along the unit vector `along` passes within
/// `within` of `point`, ahead of `from`.
pub fn passes(from: Vector, along: Vector, point: Vector, within: f32) -> bool {
    let away: Vector = std::array::from_fn(|i| point[i] - from[i]);
    let ahead = dot(away, along);
    ahead > 0.0 && dot(away, away) - ahead * ahead <= within * within
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Vector, b: Vector) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-3)
    }

    #[test]
    fn the_directions_follow_the_view() {
        let [forward, right, up] = axes(0.0, 0.0);
        assert!(close(forward, [1.0, 0.0, 0.0]) && close(right, [0.0, 1.0, 0.0]) && close(up, [0.0, 0.0, 1.0]));
        assert!(close(axes(90.0, 0.0)[0], [0.0, 0.0, 1.0]));
        assert!(close(axes(0.0, 90.0)[1], [-1.0, 0.0, 0.0]));
    }

    #[test]
    fn what_is_straight_ahead_is_in_the_middle() {
        let see = |point| on_screen([0.0; 3], 0.0, 0.0, 90.0, (800, 600), point);
        assert_eq!(see([100.0, 0.0, 0.0]), Some((400, 300)));
        assert_eq!(see([100.0, 100.0, 0.0]), Some((800, 300)), "the edge at half the field of view");
        assert_eq!(see([100.0, 0.0, 75.0]), Some((400, 0)));
        assert_eq!(see([-100.0, 0.0, 0.0]), None);
    }

    #[test]
    fn a_line_passes_what_is_beside_it() {
        let along = [1.0, 0.0, 0.0];
        assert!(passes([0.0; 3], along, [50.0, 10.0, 0.0], 35.0));
        assert!(!passes([0.0; 3], along, [50.0, 40.0, 0.0], 35.0));
        assert!(!passes([0.0; 3], along, [-50.0, 0.0, 0.0], 35.0));
    }
}
