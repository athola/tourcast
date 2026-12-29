//! How far the camera turned between two frames filmed from one spot.

use std::ops::RangeInclusive;

pub type Point = [f64; 2];
pub type Mat3 = [[f64; 3]; 3];

pub const IDENTITY: Mat3 = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

pub fn transpose(m: &Mat3) -> Mat3 {
    [0, 1, 2].map(|r| [0, 1, 2].map(|c| m[c][r]))
}

fn multiply(a: &Mat3, b: &Mat3) -> Mat3 {
    [0, 1, 2].map(|r| [0, 1, 2].map(|c| (0..3).map(|k| a[r][k] * b[k][c]).sum()))
}

pub fn apply(m: &Mat3, v: [f64; 3]) -> [f64; 3] {
    [0, 1, 2].map(|r| m[r][0] * v[0] + m[r][1] * v[1] + m[r][2] * v[2])
}

/// The rotation about `axis` by its length in radians.
pub fn turned(axis: [f64; 3]) -> Mat3 {
    let angle = axis.iter().map(|a| a * a).sum::<f64>().sqrt();
    if angle < 1e-12 {
        return IDENTITY;
    }
    let [x, y, z] = axis.map(|a| a / angle);
    let (s, c) = angle.sin_cos();
    let t = 1.0 - c;
    [
        [t * x * x + c, t * x * y - s * z, t * x * z + s * y],
        [t * x * y + s * z, t * y * y + c, t * y * z - s * x],
        [t * x * z - s * y, t * y * z + s * x, t * z * z + c],
    ]
}

/// The exact rotation nearest `m`. Rounding makes a chain of products drift, and
/// predicting each frame from the last two doubles that drift every time.
fn squared_up(m: &Mat3) -> Mat3 {
    let dot = |a: [f64; 3], b: [f64; 3]| (0..3).map(|i| a[i] * b[i]).sum::<f64>();
    let unit = |v: [f64; 3]| v.map(|x| x / dot(v, v).sqrt());
    let x = unit(m[0]);
    let along = dot(m[1], x);
    let y = unit([0, 1, 2].map(|i| m[1][i] - along * x[i]));
    let z = [
        x[1] * y[2] - x[2] * y[1],
        x[2] * y[0] - x[0] * y[2],
        x[0] * y[1] - x[1] * y[0],
    ];
    [x, y, z]
}

/// A pinhole camera, with pixel centres on whole numbers.
#[derive(Debug, Clone)]
pub struct Camera {
    focal: f64,
    centre: Point,
}

impl Camera {
    pub fn new(width: usize, height: usize, fov_degrees: f64) -> Self {
        Self {
            focal: height as f64 / 2.0 / (fov_degrees.to_radians() / 2.0).tan(),
            centre: [width, height].map(|n| (n as f64 - 1.0) / 2.0),
        }
    }

    fn ray(&self, p: Point) -> [f64; 3] {
        [
            (p[0] - self.centre[0]) / self.focal,
            (p[1] - self.centre[1]) / self.focal,
            1.0,
        ]
    }

    /// Where `p` goes when the camera turns.
    pub fn turn(&self, turn: &Mat3, p: Point) -> Point {
        let v = apply(turn, self.ray(p));
        [0, 1].map(|i| v[i] / v[2] * self.focal + self.centre[i])
    }

    /// The same view drawn `scale` times smaller.
    fn shrunk(&self, scale: f64) -> Self {
        Self {
            focal: self.focal / scale,
            centre: self.centre.map(|c| (c + 0.5) / scale - 0.5),
        }
    }
}

#[derive(Clone)]
pub struct Gray {
    width: usize,
    height: usize,
    data: Vec<f32>,
}

impl Gray {
    pub fn from_bytes(width: usize, height: usize, bytes: &[u8]) -> Self {
        let data = bytes.iter().map(|b| f32::from(*b)).collect();
        Self {
            width,
            height,
            data,
        }
    }

    fn at(&self, x: usize, y: usize) -> f64 {
        f64::from(self.data[y * self.width + x])
    }

    fn halved(&self) -> Self {
        let (width, height) = (self.width / 2, self.height / 2);
        let mut data = Vec::with_capacity(width * height);
        for y in 0..height {
            for x in 0..width {
                let (x, y) = (x * 2, y * 2);
                let sum =
                    self.at(x, y) + self.at(x + 1, y) + self.at(x, y + 1) + self.at(x + 1, y + 1);
                data.push((sum / 4.0) as f32);
            }
        }
        Self {
            width,
            height,
            data,
        }
    }

    /// Brightness and its slope at `p`, unless too near the border.
    fn sample(&self, p: Point) -> Option<(f64, Point)> {
        if !(p[0] >= 1.0 && p[1] >= 1.0) {
            return None;
        }
        let (x, y) = (p[0] as usize, p[1] as usize);
        if x + 2 >= self.width || y + 2 >= self.height {
            return None;
        }
        let (tx, ty) = (p[0] - x as f64, p[1] - y as f64);
        let mix = |f: &dyn Fn(usize, usize) -> f64| {
            (f(x, y) * (1.0 - tx) + f(x + 1, y) * tx) * (1.0 - ty)
                + (f(x, y + 1) * (1.0 - tx) + f(x + 1, y + 1) * tx) * ty
        };
        Some((
            mix(&|x, y| self.at(x, y)),
            [
                mix(&|x, y| (self.at(x + 1, y) - self.at(x - 1, y)) / 2.0),
                mix(&|x, y| (self.at(x, y + 1) - self.at(x, y - 1)) / 2.0),
            ],
        ))
    }
}

/// The same picture at several sizes, largest first.
fn pyramid(image: Gray) -> Vec<Gray> {
    let mut levels = vec![image];
    while levels.len() < 4 && levels[levels.len() - 1].width > 160 {
        levels.push(levels[levels.len() - 1].halved());
    }
    levels
}

/// Points with enough detail to be recognised, on a grid.
fn landmarks(image: &Gray) -> Vec<(Point, f64)> {
    let step = (image.width * image.height / 40_000).isqrt().max(1);
    let mut found = Vec::new();
    for y in (1..image.height - 2).step_by(step) {
        for x in (1..image.width - 2).step_by(step) {
            let p = [x as f64, y as f64];
            if let Some((value, slope)) = image.sample(p)
                && slope[0].hypot(slope[1]) > 4.0
            {
                found.push((p, value));
            }
        }
    }
    found
}

fn solve(a: &Mat3, b: [f64; 3]) -> Option<[f64; 3]> {
    let det = |m: &Mat3| {
        m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
            - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
    };
    let whole = det(a);
    if whole.abs() < 1e-9 {
        return None;
    }
    Some([0, 1, 2].map(|c| {
        let mut m = *a;
        (0..3).for_each(|r| m[r][c] = b[r]);
        det(&m) / whole
    }))
}

/// Improve `turn` until the landmarks land on matching brightness. Returns the
/// typical mismatch left, in brightness levels.
fn refine(camera: &Camera, marks: &[(Point, f64)], image: &Gray, turn: &mut Mat3) -> f64 {
    let mut left = f64::INFINITY;
    for _ in 0..15 {
        let (mut a, mut b) = ([[0.0; 3]; 3], [0.0; 3]);
        let mut misses = Vec::new();
        for (p, value) in marks {
            let v = apply(turn, camera.ray(*p));
            let at = [0, 1].map(|i| v[i] / v[2] * camera.focal + camera.centre[i]);
            let Some((seen, slope)) = image.sample(at) else {
                continue;
            };
            let miss = seen - value;
            misses.push(miss.abs());
            // Change in brightness for a small extra turn about each axis.
            let [gx, gy] = slope.map(|g| g * camera.focal / v[2]);
            let gz = -(gx * v[0] + gy * v[1]) / v[2];
            let j = [
                v[1] * gz - v[2] * gy,
                v[2] * gx - v[0] * gz,
                v[0] * gy - v[1] * gx,
            ];
            let weight = 1.0 / (1.0 + (miss / 8.0).powi(2));
            for r in 0..3 {
                b[r] -= weight * j[r] * miss;
                for c in 0..3 {
                    a[r][c] += weight * j[r] * j[c];
                }
            }
        }
        if misses.len() < 100 {
            return f64::INFINITY;
        }
        let middle = misses.len() / 2;
        left = *misses.select_nth_unstable_by(middle, f64::total_cmp).1;
        let Some(step) = solve(&a, b) else {
            return f64::INFINITY;
        };
        *turn = squared_up(&multiply(&turned(step), turn));
        if step.iter().all(|s| s.abs() * camera.focal < 0.002) {
            break;
        }
    }
    left
}

/// The rotation from the key frame to each frame of the shot. `gray` gives
/// frames at half the camera's size.
pub fn align(
    camera: &Camera,
    key: usize,
    shot: RangeInclusive<usize>,
    gray: impl Fn(usize) -> Gray,
) -> Result<Vec<Mat3>, String> {
    let marks: Vec<_> = pyramid(gray(key))
        .iter()
        .enumerate()
        .map(|(i, level)| (camera.shrunk(f64::from(2 << i)), landmarks(level)))
        .collect();
    let first = *shot.start();
    let mut turns = vec![IDENTITY; shot.end() - first + 1];
    let mut follow = |frames: &mut dyn Iterator<Item = usize>| {
        let (mut before, mut last) = (IDENTITY, IDENTITY);
        for i in frames {
            // The camera keeps turning at about the same speed.
            let mut turn = multiply(&multiply(&last, &transpose(&before)), &last);
            let mut left = f64::INFINITY;
            for ((camera, marks), level) in marks.iter().zip(pyramid(gray(i)).iter()).rev() {
                left = refine(camera, marks, level, &mut turn);
            }
            if left > 6.0 {
                return Err(format!(
                    "frame {i} is not a turn of frame {key}: check that the shot holds no cut or \
                     fade, and that the field of view is right"
                ));
            }
            turns[i - first] = turn;
            (before, last) = (last, turn);
        }
        Ok(())
    };
    follow(&mut (key + 1..=*shot.end()))?;
    follow(&mut (first..key).rev())?;
    Ok(turns)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(camera: &Camera, turn: &Mat3) -> Gray {
        let back = transpose(turn);
        let bytes: Vec<u8> = (0..300 * 400)
            .map(|i| {
                let p = camera.turn(&back, [f64::from(i % 400), f64::from(i / 400)]);
                let wave = (p[0] / 9.0).sin() * (p[1] / 11.0).cos() + (p[0] * p[1] / 3000.0).sin();
                (128.0 + 50.0 * wave) as u8
            })
            .collect();
        Gray::from_bytes(400, 300, &bytes)
    }

    #[test]
    fn a_turning_camera_is_followed_to_a_fraction_of_a_pixel() {
        let camera = Camera::new(800, 600, 75.0);
        let half = camera.shrunk(2.0);
        let truth = |i: usize| turned([0.001 * i as f64, 0.006 * i as f64, 0.0]);
        let turns = align(&camera, 3, 0..=59, |i| picture(&half, &truth(i))).unwrap();
        let from_key = |i: usize| multiply(&truth(i), &transpose(&truth(3)));
        for (i, turn) in turns.iter().enumerate() {
            let [a, b] = [&from_key(i), turn].map(|t| camera.turn(t, [500.0, 200.0]));
            let off = (a[0] - b[0]).hypot(a[1] - b[1]);
            assert!(off < 0.2, "frame {i} is {off} pixels out");
        }
    }

    #[test]
    fn a_cut_inside_a_shot_is_refused() {
        let camera = Camera::new(800, 600, 75.0);
        let half = camera.shrunk(2.0);
        let gray = |i: usize| {
            let mut image = picture(&half, &IDENTITY);
            if i == 2 {
                image.data.reverse();
            }
            image
        };
        let error = align(&camera, 0, 0..=2, gray).unwrap_err();
        assert!(error.contains("frame 2"), "got {error}");
    }
}
