//! Straightens the ragged edges Matterport's stitching leaves on counters, fan
//! blades and beams, using only pixels already in the frame.
//!
//! At one stop the camera turns and never moves, so a single rotation relates
//! any two frames. Each edge is measured once, in a key frame, and carried to
//! the others by that rotation. The repair therefore stays on the object
//! instead of being found afresh, slightly differently, in every frame.

use std::io::{Read, Write};
use std::process::{Child, Command, Stdio};

use camino::Utf8Path;
use serde::Deserialize;

use crate::VideoError;
use crate::rotation::{Camera, Gray, Mat3, Point, align, transpose};

/// Which edges of which shots to straighten.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    /// Vertical field of view of the footage. Showcase uses 75 degrees.
    #[serde(default = "showcase_fov")]
    pub fov_degrees: f64,
    pub shots: Vec<Shot>,
}

fn showcase_fov() -> f64 {
    75.0
}

/// A run of frames filmed from one spot.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shot {
    /// First frame, counting from 0.
    pub first: usize,
    /// Last frame, included.
    pub last: usize,
    pub edges: Vec<Edge>,
}

/// One edge that is straight, or gently curved, in the real house.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edge {
    pub name: String,
    /// The frame `from` and `to` were read from. The whole edge must be in it.
    pub key: usize,
    /// Pixel at one end of the edge. Within `reach` is close enough.
    pub from: [f64; 2],
    pub to: [f64; 2],
    /// Points a curved edge passes through on the way. A curve is drawn exactly
    /// where it is given; a straight edge is fitted to the picture.
    #[serde(default)]
    pub via: Vec<[f64; 2]>,
    /// How far the ragged edge strays from the line, in pixels.
    pub reach: f64,
    /// Stray picture to clear on the upper (or left) and lower (or right) side
    /// of the line, in pixels.
    #[serde(default)]
    pub clear: [f64; 2],
    /// Repair right up to both ends instead of fading out towards them.
    #[serde(default)]
    pub hard_ends: bool,
}

/// An edge measured in its key frame. `s` runs along the longer axis and `n`
/// across it, so an upright that meets the edge stays upright when repaired.
#[derive(Debug)]
struct Seam {
    steep: bool,
    start: f64,
    /// For each step along `s`: the true edge, then how far the clean picture
    /// on each side reaches, all as offsets on the `n` axis.
    line: Vec<f64>,
    low: Vec<f64>,
    high: Vec<f64>,
    ease: f64,
    hard_ends: bool,
    /// Whether each side is a surface to clear, which has no uprights to keep.
    clears: [bool; 2],
}

/// Pixels next to a boundary that hold a mixture of both sides.
const BLUR: f64 = 5.0;
/// Half-width of the rebuilt edge, to match the softness of the photo.
const SOFTNESS: f64 = 2.0;

struct Repair {
    low: Point,
    high: Point,
    mix: f64,
    alpha: f64,
}

/// An RGB frame, packed.
#[derive(Clone)]
struct Frame {
    width: usize,
    height: usize,
    data: Vec<u8>,
}

impl Frame {
    fn pixel(&self, x: i64, y: i64) -> [f64; 3] {
        let x = x.clamp(0, self.width as i64 - 1) as usize;
        let y = y.clamp(0, self.height as i64 - 1) as usize;
        let i = (y * self.width + x) * 3;
        [0, 1, 2].map(|c| f64::from(self.data[i + c]))
    }

    /// Bicubic, so moved pixels stay as sharp as the ones beside them.
    fn sample(&self, p: Point) -> [f64; 3] {
        let (fx, fy) = (p[0].floor(), p[1].floor());
        let (wx, wy) = (cubic(p[0] - fx), cubic(p[1] - fy));
        let mut out = [0.0; 3];
        for (j, wy) in wy.iter().enumerate() {
            for (i, wx) in wx.iter().enumerate() {
                let px = self.pixel(fx as i64 + i as i64 - 1, fy as i64 + j as i64 - 1);
                for c in 0..3 {
                    out[c] += px[c] * wx * wy;
                }
            }
        }
        out
    }
}

fn cubic(t: f64) -> [f64; 4] {
    let (t2, t3) = (t * t, t * t * t);
    [
        (-t3 + 2.0 * t2 - t) / 2.0,
        (3.0 * t3 - 5.0 * t2 + 2.0) / 2.0,
        (-3.0 * t3 + 4.0 * t2 + t) / 2.0,
        (t3 - t2) / 2.0,
    ]
}

/// A smooth curve through `points`, which are in order of their first
/// coordinate. Two points make a straight line.
fn curve(points: &[Point], s: f64) -> f64 {
    let slope = |a: usize, b: usize| (points[b][1] - points[a][1]) / (points[b][0] - points[a][0]);
    let last = points.len() - 1;
    let i = points.partition_point(|p| p[0] <= s).clamp(1, last) - 1;
    let [from, to] = [i, i + 1].map(|k| slope(k.saturating_sub(1), (k + 1).min(last)));
    let width = points[i + 1][0] - points[i][0];
    let t = ((s - points[i][0]) / width).clamp(0.0, 1.0);
    let (t2, t3) = (t * t, t * t * t);
    (2.0 * t3 - 3.0 * t2 + 1.0) * points[i][1]
        + (t3 - 2.0 * t2 + t) * width * from
        + (3.0 * t2 - 2.0 * t3) * points[i + 1][1]
        + (t3 - t2) * width * to
}

fn smoothstep(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mean(values: &[f64]) -> f64 {
    values.iter().sum::<f64>() / values.len() as f64
}

/// `f` over the values within `radius` of each one.
fn windowed(values: &[f64], radius: usize, f: impl Fn(&[f64]) -> f64) -> Vec<f64> {
    (0..values.len())
        .map(|i| f(&values[i.saturating_sub(radius)..(i + radius + 1).min(values.len())]))
        .collect()
}

impl Seam {
    fn measure(edge: &Edge, key: &Frame) -> Result<Self, VideoError> {
        let bad = |why: &str| VideoError::Straighten(format!("edge `{}` {why}", edge.name));
        let mut points = vec![edge.from];
        points.extend(&edge.via);
        points.push(edge.to);
        let inside = |p: &Point| {
            (0.0..key.width as f64).contains(&p[0]) && (0.0..key.height as f64).contains(&p[1])
        };
        if !points.iter().all(inside) {
            return Err(bad("runs outside its key frame"));
        }
        let steep = (edge.to[1] - edge.from[1]).abs() > (edge.to[0] - edge.from[0]).abs();
        if steep {
            points.iter_mut().for_each(|p| p.reverse());
        }
        if points[0][0] > points[points.len() - 1][0] {
            points.reverse();
        }
        if points.windows(2).any(|w| w[1][0] - w[0][0] < 1.0) {
            return Err(bad("doubles back on itself; split it into two edges"));
        }
        let start = points[0][0].round();
        let count = (points[points.len() - 1][0].round() - start) as usize + 1;
        if count < 24 || edge.reach < 2.0 {
            return Err(bad("is under 24 pixels long, or its reach is under 2"));
        }
        let guess: Vec<f64> = (0..count)
            .map(|i| curve(&points, start + i as f64))
            .collect();

        let offsets = find_boundary(key, edge, steep, start, &guess);
        let (slope, shift) = if edge.via.is_empty() {
            fit_line(&offsets)
        } else {
            (0.0, 0.0)
        };
        let boundary: Vec<f64> = guess.iter().zip(&offsets).map(|(g, o)| g + o).collect();
        let mut line: Vec<f64> = (0..count)
            .map(|i| guess[i] + shift + slope * i as f64)
            .collect();

        let ease = (count as f64 / 6.0).min(30.0);
        if edge.via.is_empty() && !edge.hard_ends {
            // Meet the untouched edge where the repair stops, or it leaves a step.
            let settled = windowed(&boundary, 6, mean);
            for (i, line) in line.iter_mut().enumerate() {
                let t = smoothstep(i.min(count - 1 - i) as f64 / ease);
                *line = *line * t + settled[i] * (1.0 - t);
            }
        }

        let min = |v: &[f64]| v.iter().copied().fold(f64::INFINITY, f64::min);
        let max = |v: &[f64]| v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let limit = |pick: &dyn Fn(&[f64]) -> f64, sign: f64, clear: f64| {
            let edge: Vec<f64> = boundary
                .iter()
                .zip(&line)
                .map(|(b, l)| {
                    let stray = if clear > 0.0 { l + sign * clear } else { *b };
                    pick(&[*b, stray]) + sign * BLUR
                })
                .collect();
            windowed(&windowed(&edge, 6, pick), 4, mean)
        };
        let low = limit(&min, -1.0, edge.clear[0]);
        let high = limit(&max, 1.0, edge.clear[1]);

        Ok(Self {
            steep,
            start,
            line,
            low,
            high,
            ease,
            hard_ends: edge.hard_ends,
            clears: edge.clear.map(|c| c > 0.0),
        })
    }

    /// Where a key-frame point should take its picture from, if it changes.
    fn repair(&self, p: Point) -> Option<Repair> {
        let [s, n] = if self.steep { [p[1], p[0]] } else { p };
        let s = s - self.start;
        let last = (self.line.len() - 1) as f64;
        if !(0.0..=last).contains(&s) {
            return None;
        }
        let at = |v: &[f64]| {
            let i = (s as usize).min(v.len() - 2);
            let t = s - i as f64;
            v[i] * (1.0 - t) + v[i + 1] * t
        };
        let (line, low, high) = (at(&self.line), at(&self.low), at(&self.high));
        if n < low.min(line - SOFTNESS) || n > high.max(line + SOFTNESS) {
            return None;
        }
        // Past its own clean picture, each side continues as a mirror image:
        // square to the edge on a plain surface, which keeps its texture from
        // slanting, and along `n` elsewhere, which keeps uprights upright.
        let slope = {
            let [a, b] = [s - 8.0, s + 8.0].map(|s| s.clamp(0.0, last) as usize);
            (self.line[b] - self.line[a]) / (b - a) as f64
        };
        let mirror = |limit: f64, square: bool| {
            let past = n - limit;
            let (along, across) = if square {
                let scale = 2.0 * past / (1.0 + slope * slope);
                (scale * slope, scale)
            } else {
                (0.0, 2.0 * past)
            };
            let (s, n) = (s + self.start + along, n - across);
            if self.steep { [n, s] } else { [s, n] }
        };
        Some(Repair {
            low: if n < low {
                p
            } else {
                mirror(low, self.clears[0])
            },
            high: if n > high {
                p
            } else {
                mirror(high, self.clears[1])
            },
            mix: smoothstep((n - line + SOFTNESS) / (2.0 * SOFTNESS)),
            alpha: if self.hard_ends {
                1.0
            } else {
                smoothstep(s.min(last - s) / (self.ease / 2.0))
            },
        })
    }

    /// Key-frame corners of everything the repair can touch.
    fn corners(&self) -> [Point; 4] {
        let low = self.low.iter().chain(&self.line).copied();
        let high = self.high.iter().chain(&self.line).copied();
        let low = low.fold(f64::INFINITY, f64::min) - SOFTNESS;
        let high = high.fold(f64::NEG_INFINITY, f64::max) + SOFTNESS;
        let end = self.start + self.line.len() as f64;
        [
            [self.start, low],
            [end, low],
            [self.start, high],
            [end, high],
        ]
        .map(|[s, n]| if self.steep { [n, s] } else { [s, n] })
    }

    /// `turn` takes key-frame points to this frame.
    fn apply(&self, frame: &mut Frame, camera: &Camera, turn: &Mat3) {
        let corners = self.corners().map(|p| camera.turn(turn, p));
        let bound = |axis: usize, size: usize| {
            let v = corners.map(|p| p[axis]);
            let low = v.iter().copied().fold(f64::INFINITY, f64::min) - 2.0;
            let high = v.iter().copied().fold(f64::NEG_INFINITY, f64::max) + 2.0;
            low.clamp(0.0, size as f64) as usize..high.clamp(0.0, size as f64) as usize
        };
        let (columns, rows) = (bound(0, frame.width), bound(1, frame.height));
        if columns.is_empty() || rows.is_empty() {
            return;
        }
        let source = frame.clone();
        let back = transpose(turn);
        for y in rows {
            for x in columns.clone() {
                let Some(fix) = self.repair(camera.turn(&back, [x as f64, y as f64])) else {
                    continue;
                };
                let low = source.sample(camera.turn(turn, fix.low));
                let high = source.sample(camera.turn(turn, fix.high));
                let i = (y * source.width + x) * 3;
                for c in 0..3 {
                    let new = low[c] * (1.0 - fix.mix) + high[c] * fix.mix;
                    let old = f64::from(source.data[i + c]);
                    frame.data[i + c] = (old + (new - old) * fix.alpha).round() as u8;
                }
            }
        }
    }
}

/// The offset from `guess` at which the picture changes from one side to the
/// other: the split that best sorts the pixels across the line into two colours.
fn find_boundary(key: &Frame, edge: &Edge, steep: bool, start: f64, guess: &[f64]) -> Vec<f64> {
    let reach = edge.reach.ceil() as i64;
    let outer = reach + 8;
    let at = |i: usize, n: i64| {
        let (s, n) = (start as i64 + i as i64, guess[i].round() as i64 + n);
        if steep {
            key.pixel(n, s)
        } else {
            key.pixel(s, n)
        }
    };
    // What lies on each side, away from both the damage and anything to clear.
    let side = |sign: i64, clear: f64| -> Vec<[f64; 3]> {
        let from = reach.max(clear.ceil() as i64);
        (0..guess.len())
            .map(|i| {
                let mut sum = [0.0; 3];
                for n in from..from + 8 {
                    let px = at(i, sign * n);
                    (0..3).for_each(|c| sum[c] += px[c] / 8.0);
                }
                sum
            })
            .collect()
    };
    let smooth = |v: Vec<[f64; 3]>| {
        let channel = |c: usize| {
            let v: Vec<f64> = v.iter().map(|p| p[c]).collect();
            windowed(&v, 6, mean)
        };
        let [r, g, b] = [0, 1, 2].map(channel);
        (0..v.len()).map(|i| [r[i], g[i], b[i]]).collect::<Vec<_>>()
    };
    let (low, high) = (
        smooth(side(-1, edge.clear[0])),
        smooth(side(1, edge.clear[1])),
    );
    (0..guess.len())
        .map(|i| {
            let gap = [0, 1, 2].map(|c| high[i][c] - low[i][c]);
            let size = gap.iter().map(|g| g * g).sum::<f64>().max(1.0);
            // 0 looks like the low side, 1 like the high side.
            let likeness: Vec<f64> = (-outer..=outer)
                .map(|n| {
                    let px = at(i, n);
                    let dot: f64 = (0..3).map(|c| (px[c] - low[i][c]) * gap[c]).sum();
                    (dot / size).clamp(0.0, 1.0)
                })
                .collect();
            let mut cost: f64 = likeness.iter().map(|t| 1.0 - t).sum();
            let mut best = (f64::INFINITY, 0.0);
            for (n, t) in (-outer..=outer).zip(&likeness) {
                if (-reach..=reach).contains(&n) && cost < best.0 {
                    best = (cost, n as f64 - 0.5);
                }
                cost += 2.0 * t - 1.0;
            }
            best.1 + guess[i].round() - guess[i]
        })
        .collect()
}

/// Slope and intercept of the line most of the values agree on.
fn fit_line(values: &[f64]) -> (f64, f64) {
    let (mut slope, mut shift) = (0.0, {
        let mut sorted = values.to_vec();
        sorted.sort_by(f64::total_cmp);
        sorted[sorted.len() / 2]
    });
    for _ in 0..30 {
        let (mut w, mut x, mut y, mut xx, mut xy) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for (i, v) in values.iter().enumerate() {
            let s = i as f64;
            let weight = 1.0 / (1.0 + ((v - shift - slope * s) / 3.0).powi(2));
            w += weight;
            x += weight * s;
            y += weight * v;
            xx += weight * s * s;
            xy += weight * s * v;
        }
        slope = (w * xy - x * y) / (w * xx - x * x);
        shift = (y - slope * x) / w;
    }
    (slope, shift)
}

fn frame_size(footage: &Utf8Path) -> Result<(usize, usize), VideoError> {
    let mut probe = Command::new("ffprobe");
    probe
        .args(["-v", "error", "-select_streams", "v:0"])
        .args(["-show_entries", "stream=width,height", "-of", "csv=p=0"])
        .arg(footage);
    let output = probe.output().map_err(missing)?;
    let text = String::from_utf8_lossy(&output.stdout);
    let size = text.trim().split_once(',');
    size.and_then(|(w, h)| Some((w.parse().ok()?, h.trim_matches(',').parse().ok()?)))
        .ok_or_else(|| VideoError::Straighten(format!("could not read the size of `{footage}`")))
}

fn missing(e: std::io::Error) -> VideoError {
    match e.kind() {
        std::io::ErrorKind::NotFound => VideoError::NotInstalled,
        _ => e.into(),
    }
}

fn decoder(footage: &Utf8Path, filter: &str, format: &str) -> Result<Child, VideoError> {
    Command::new("ffmpeg")
        .args(["-v", "error", "-nostdin", "-i", footage.as_str()])
        .args(["-vf", filter, "-fps_mode", "passthrough"])
        .args(["-f", "rawvideo", "-pix_fmt", format, "-"])
        .stdout(Stdio::piped())
        .spawn()
        .map_err(missing)
}

/// Read one frame, or `None` at the end of the footage.
fn next_frame(from: &mut impl Read, size: usize) -> Result<Option<Vec<u8>>, VideoError> {
    let mut data = Vec::with_capacity(size);
    from.take(size as u64).read_to_end(&mut data)?;
    match data.len() {
        0 => Ok(None),
        n if n == size => Ok(Some(data)),
        _ => Err(VideoError::Straighten("the footage ends mid-frame".into())),
    }
}

fn finish(mut child: Child, what: &str) -> Result<(), VideoError> {
    let status = child.wait()?;
    if status.success() {
        return Ok(());
    }
    Err(VideoError::Ffmpeg {
        code: status.code().unwrap_or(-1),
        stderr: format!("could not {what}; see the message above"),
    })
}

/// The colours the recorder and every other step use.
const TO_RGB: &str = "scale=in_color_matrix=bt709:in_range=tv:flags=accurate_rnd+full_chroma_int";
const FROM_RGB: &str =
    "scale=out_color_matrix=bt709:out_range=tv:flags=accurate_rnd+full_chroma_int";

/// Write `footage` to `out` with the planned edges straightened. Pixels away
/// from those edges are not touched, apart from being encoded again.
pub fn straighten(footage: &Utf8Path, plan: &Plan, out: &Utf8Path) -> Result<(), VideoError> {
    let (width, height) = frame_size(footage)?;
    let camera = Camera::new(width, height, plan.fov_degrees);

    let half = (width / 2, height / 2);
    let filter = format!("scale={}:{}:flags=area", half.0, half.1);
    let mut child = decoder(footage, &filter, "gray")?;
    let mut pipe = child.stdout.take().expect("stdout is piped");
    let mut small = Vec::new();
    while let Some(data) = next_frame(&mut pipe, half.0 * half.1)? {
        small.push(data);
    }
    finish(child, "read the footage")?;
    let gray = |i: usize| Gray::from_bytes(half.0, half.1, &small[i]);

    // For each frame, the edges it shows and how far it is turned from their key.
    let mut work: Vec<Vec<(usize, Mat3)>> = vec![Vec::new(); small.len()];
    let mut seams = Vec::new();
    for shot in &plan.shots {
        if shot.first > shot.last || shot.last >= small.len() {
            return Err(VideoError::Straighten(format!(
                "shot {}-{} is not in this footage, which has {} frames",
                shot.first,
                shot.last,
                small.len()
            )));
        }
        let mut keys: Vec<(usize, Vec<Mat3>, Frame)> = Vec::new();
        for edge in &shot.edges {
            if !(shot.first..=shot.last).contains(&edge.key) {
                return Err(VideoError::Straighten(format!(
                    "the key frame of edge `{}` is outside its shot",
                    edge.name
                )));
            }
            let known = keys.iter().position(|k| k.0 == edge.key);
            let at = match known {
                Some(at) => at,
                None => {
                    let turns = align(&camera, edge.key, shot.first..=shot.last, gray)
                        .map_err(VideoError::Straighten)?;
                    let filter = format!("select=eq(n\\,{}),{TO_RGB}", edge.key);
                    let mut child = decoder(footage, &filter, "rgb24")?;
                    let mut pipe = child.stdout.take().expect("stdout is piped");
                    let data = next_frame(&mut pipe, width * height * 3)?;
                    finish(child, "read a key frame")?;
                    let data = data.ok_or_else(|| {
                        VideoError::Straighten(format!("frame {} is missing", edge.key))
                    })?;
                    keys.push((
                        edge.key,
                        turns,
                        Frame {
                            width,
                            height,
                            data,
                        },
                    ));
                    keys.len() - 1
                }
            };
            let (_, turns, key) = &mut keys[at];
            let seam = Seam::measure(edge, key)?;
            // Edges can meet, so each is measured after the ones before it.
            seam.apply(key, &camera, &turns[edge.key - shot.first]);
            for (i, turn) in turns.iter().enumerate() {
                work[shot.first + i].push((seams.len(), *turn));
            }
            seams.push(seam);
        }
    }
    drop(small);

    let mut decoder = decoder(footage, TO_RGB, "rgb24")?;
    let mut frames = decoder.stdout.take().expect("stdout is piped");
    let mut encoder = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24"])
        .args(["-s", &format!("{width}x{height}"), "-r", "30", "-i", "-"])
        .args(["-vf", FROM_RGB, "-c:v", "libx264", "-crf", "12"])
        .args(["-preset", "medium", "-pix_fmt", "yuv420p"])
        .args(["-colorspace", "bt709", "-color_primaries", "bt709"])
        .args(["-color_trc", "bt709", "-color_range", "tv"])
        .args(["-movflags", "+faststart", out.as_str()])
        .stdin(Stdio::piped())
        .spawn()
        .map_err(missing)?;
    let mut sink = encoder.stdin.take().expect("stdin is piped");
    let threads = std::thread::available_parallelism().map_or(4, |n| (n.get() / 2).max(1));
    for batch in work.chunks(threads) {
        let mut loaded = Vec::new();
        for _ in batch {
            let data = next_frame(&mut frames, width * height * 3)?
                .ok_or_else(|| VideoError::Straighten("the footage ended early".into()))?;
            loaded.push(Frame {
                width,
                height,
                data,
            });
        }
        std::thread::scope(|scope| {
            for (frame, jobs) in loaded.iter_mut().zip(batch) {
                let (seams, camera) = (&seams, &camera);
                scope.spawn(move || {
                    for (seam, turn) in jobs {
                        seams[*seam].apply(frame, camera, turn);
                    }
                });
            }
        });
        for frame in loaded {
            sink.write_all(&frame.data)?;
        }
    }
    drop(sink);
    drop(frames);
    finish(decoder, "read the footage")?;
    finish(encoder, "write the straightened footage")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rotation::{IDENTITY, turned};

    const LIGHT: f64 = 200.0;
    const DARK: f64 = 40.0;

    /// A light counter over a dark cabinet, meeting at y = 100 + x/4 but bitten
    /// by up to 6 pixels, with a stripe pattern so misplaced picture shows.
    fn scene(p: Point) -> f64 {
        let bite = [0.0, 5.0, -5.0, 6.0, -6.0, 0.0][(p[0] / 9.0) as usize % 6];
        let stripe = 6.0 * (p[0] / 7.0).sin();
        if p[1] < 100.0 + p[0] / 4.0 + bite {
            LIGHT + stripe
        } else {
            DARK + stripe
        }
    }

    fn picture(camera: &Camera, turn: &Mat3) -> Frame {
        let back = transpose(turn);
        let mut data = Vec::new();
        for y in 0..300 {
            for x in 0..400 {
                let v = scene(camera.turn(&back, [f64::from(x), f64::from(y)]));
                data.extend([v.round() as u8; 3]);
            }
        }
        Frame {
            width: 400,
            height: 300,
            data,
        }
    }

    fn edge() -> Edge {
        Edge {
            name: "counter".into(),
            key: 0,
            from: [20.0, 108.0],
            to: [380.0, 192.0],
            via: Vec::new(),
            reach: 12.0,
            clear: [0.0; 2],
            hard_ends: false,
        }
    }

    /// Worst distance from the true line to where light turns to dark.
    fn worst(frame: &Frame, camera: &Camera, turn: &Mat3) -> f64 {
        (60..340)
            .map(|x| {
                let y = (240..1040)
                    .map(|y| f64::from(y) / 4.0)
                    .find(|y| frame.sample(camera.turn(turn, [f64::from(x), *y]))[0] < 120.0)
                    .unwrap();
                (y - 100.0 - f64::from(x) / 4.0).abs()
            })
            .fold(0.0, f64::max)
    }

    #[test]
    fn a_bitten_edge_comes_out_straight_in_every_frame() {
        let camera = Camera::new(400, 300, 75.0);
        let seam = Seam::measure(&edge(), &picture(&camera, &IDENTITY)).unwrap();
        for turn in [IDENTITY, turned([0.02, -0.12, 0.01])] {
            let mut frame = picture(&camera, &turn);
            assert!(worst(&frame, &camera, &turn) > 4.5);
            seam.apply(&mut frame, &camera, &turn);
            let worst = worst(&frame, &camera, &turn);
            assert!(worst < 1.5, "still {worst} pixels out");
        }
    }

    #[test]
    fn an_edge_with_points_along_it_follows_them() {
        let camera = Camera::new(400, 300, 75.0);
        let curve = Edge {
            from: [20.0, 105.0],
            via: vec![[120.0, 130.0], [240.0, 160.0]],
            to: [380.0, 195.0],
            ..edge()
        };
        let mut frame = picture(&camera, &IDENTITY);
        assert!(worst(&frame, &camera, &IDENTITY) > 4.5);
        let seam = Seam::measure(&curve, &frame).unwrap();
        seam.apply(&mut frame, &camera, &IDENTITY);
        let worst = worst(&frame, &camera, &IDENTITY);
        assert!(worst < 1.5, "still {worst} pixels out");
    }

    #[test]
    fn picture_away_from_the_edge_is_left_exactly_alone() {
        let camera = Camera::new(400, 300, 75.0);
        let before = picture(&camera, &IDENTITY);
        let mut after = before.clone();
        let seam = Seam::measure(&edge(), &before).unwrap();
        seam.apply(&mut after, &camera, &IDENTITY);
        for y in 0..300 {
            for x in 0..400 {
                let from_line = f64::from(y) - 100.0 - f64::from(x) / 4.0;
                if from_line.abs() > 20.0 {
                    let i = (y as usize * 400 + x as usize) * 3;
                    assert_eq!(before.data[i], after.data[i], "at {x},{y}");
                }
            }
        }
    }

    #[test]
    fn an_edge_outside_its_key_frame_is_refused() {
        let camera = Camera::new(400, 300, 75.0);
        let edge = Edge {
            to: [500.0, 192.0],
            ..edge()
        };
        let error = Seam::measure(&edge, &picture(&camera, &IDENTITY)).unwrap_err();
        assert!(error.to_string().contains("outside its key frame"));
    }
}
