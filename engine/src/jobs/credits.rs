//! The end credits of one file, from what it shows: for a movie, or an episode with no other episode
//! to compare its audio with.
//!
//! Every second of the tail goes through a text detector. Credits are found in two ways: seconds
//! full of lines, from a fitted probability; and names coming one after the other over pictures,
//! from their rhythm, as long as the subtitles say that nobody speaks meanwhile.

use std::path::Path;
use std::sync::{Arc, LazyLock};

use serde::{Deserialize, Serialize};
use tokio::process::Command;
use tract_onnx::prelude::*;

use super::{JobError, output};
use crate::analysis::{Analysis, SubtitleStream};
use crate::config::Config;

/// Raised whenever a change can move a segment, so Streamline asks every file again.
pub const CREDITS_VERSION: u32 = 3;

const TAIL_SHARE: f64 = 0.25;
const MAX_WINDOW_SECS: f64 = 1200.0;
/// Read one piece at a time: the frames of twenty minutes are 500 MB.
const PIECE_SECS: f64 = 60.0;
/// Both sides are multiples of 32, as the text detector wants.
const FRAME_W: usize = 480;
const FRAME_H: usize = 288;
const FRAME_BYTES: usize = FRAME_W * FRAME_H * 3;
const BLACK_LUMA: u32 = 28;
const MIN_CREDITS_SECS: usize = 15;
const MAX_CREDITS_SECS: usize = 900;
/// Read before a hint, for the film that leads to it.
const HINT_MARGIN_SECS: f64 = 90.0;
const END_SLACK_SECS: f64 = 2.0;
const NEAR_SECS: usize = 10;

/// Per-second weights of the credits probability, in the order of `Second::features`, then the bias.
/// Fitted by `credits-eval --fit` on 10 films and 10 episodes (2026-12-16), read without their
/// hints: the weight of a hint is set by hand.
pub const WEIGHTS: [f32; FEATURES + 1] = [2.08, 2.96, 6.32, 4.68, -1.45, 2.0, -3.41];
pub const FEATURES: usize = 6;
/// How likely seconds must be to count as credits, and how likely some of them must be for the
/// stretch to be kept: credits open and close on a few names, which alone prove nothing.
const LIKELY: f32 = 0.6;
const SURE: f32 = 0.8;
const MIN_SURE_SECS: usize = 10;
/// What going from film to credits or back costs, in log-odds: about the weight of three sure
/// seconds.
const SWITCH_COST: f32 = 15.0;

/// Names over pictures: text with nobody speaking at least this often,
const RHYTHM_GAP_SECS: usize = 6;
/// for at least this long,
const RHYTHM_MIN_SECS: usize = 40;
/// and a new card at least once in this many seconds (a shop sign in a scene stays the same).
const RHYTHM_CARD_SECS: usize = 10;
/// Two stretches this close are one.
const MERGE_GAP_SECS: usize = 8;

/// A scene playing under the names holds at least this many lines of dialogue: the subtitles'
/// own credits, one or two lines, show there too.
const SCENE_MIN_LINES: usize = 3;
/// Lines further apart than this are not the same scene.
const SCENE_GAP_SECS: f64 = 30.0;
/// The film playing small over the names is a scene too, silent or not, for at least this long:
/// logos coming one after the other last six seconds.
const FRAMED_MIN_SECS: usize = 7;
const FRAMED_GAP_SECS: usize = 3;
/// How much of that time the picture is found in, and has names under it.
const FRAMED_SHARE: f64 = 0.75;
const NAMED_SHARE: f64 = 0.5;
/// The median change of a scene's picture in a second: 2 at least in Kaamelott's quietest one, 0.2
/// at most for a photo.
const MIN_MOVED: f32 = 1.0;
/// Set by the comparison of a season: an ending every episode has is no scene of one of them,
/// whatever it shows.
const SHARED_SOURCE: &str = "fingerprint";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Candidate {
    pub span: [f64; 2],
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Found {
    pub span: [f64; 2],
    pub source: String,
    pub confidence: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Credits {
    pub version: u32,
    pub path: String,
    pub credits: Vec<Found>,
    /// Where people speak or the film plays small while the names go by: scenes to watch, inside the
    /// spans of `credits`.
    pub scenes: Vec<[f64; 2]>,
}

/// What one second of the tail shows, each in 0..1.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Second {
    pub black: f32,
    /// How many lines of text there are, on a log scale.
    pub lines: f32,
    /// The share of the picture under text, ten times over.
    pub area: f32,
    /// The means of `lines` and `area` over the seconds around: cards come and go, credits stay.
    pub lines_near: f32,
    pub area_near: f32,
    /// 1 when the text is not where it was the last time there was some.
    pub card: f32,
    pub dialogue: f32,
    /// Inside a span the caller gave as a hint.
    pub hinted: f32,
    /// The film's picture made small, black around it.
    #[serde(default)]
    pub framed: Option<Framed>,
}

/// The film's picture made small to leave the names room under it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Framed {
    /// Names show under it.
    pub named: bool,
    /// How much its luma changed in a second, 0..255: a logo or a photo stays the same.
    pub moved: f32,
}

impl Second {
    pub fn features(&self) -> [f32; FEATURES] {
        [
            self.black,
            self.lines,
            self.lines_near,
            self.area_near,
            self.dialogue,
            self.hinted,
        ]
    }

    pub fn probability(&self, weights: &[f32; FEATURES + 1]) -> f32 {
        let z = self
            .features()
            .iter()
            .zip(weights)
            .map(|(f, w)| f * w)
            .sum::<f32>()
            + weights[FEATURES];
        1.0 / (1.0 + (-z).exp())
    }
}

/// The seconds of the tail, from `start` on.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Tail {
    pub start: f64,
    pub duration: f64,
    pub seconds: Vec<Second>,
    /// The spans of the lines of dialogue, from a text subtitle stream.
    #[serde(default)]
    pub lines: Vec<(f64, f64)>,
}

pub async fn run(
    cfg: &Config,
    path: &str,
    analysis: &Analysis,
    candidates: &[Candidate],
    progress: &(dyn Fn(f32) + Send + Sync),
) -> Result<Credits, JobError> {
    let candidates = with_chapters(analysis, candidates);
    let mut tail = read_tail(cfg, path, analysis, &candidates, progress).await?;
    let credits = segments(&tail, &WEIGHTS, &candidates);
    if let Some(first) = credits.first()
        && text_stream(analysis).is_none()
        && let Some(s) = full_stream(analysis, &IMAGE_CODECS)
    {
        let input = cfg.path_map.rewrite(path);
        tail.lines = image_lines(&cfg.ffprobe(), &input, s.index, first.span[0]).await;
    }
    Ok(Credits {
        version: CREDITS_VERSION,
        path: path.to_owned(),
        scenes: scenes(&credits, &tail),
        credits,
    })
}

fn scenes(credits: &[Found], tail: &Tail) -> Vec<[f64; 2]> {
    let mut out: Vec<[f64; 2]> = Vec::new();
    for c in credits {
        let mut runs: Vec<([f64; 2], usize)> = Vec::new();
        for &(start, end) in &tail.lines {
            if start < c.span[0] || start >= c.span[1] {
                continue;
            }
            let end = end.min(c.span[1]);
            match runs.last_mut() {
                Some((run, count)) if start - run[1] <= SCENE_GAP_SECS => {
                    // One sentence can be several cues shown at once.
                    *count += usize::from(start >= run[1]);
                    run[1] = run[1].max(end);
                }
                _ => runs.push(([start, end], 1)),
            }
        }
        let spoken = (runs.into_iter())
            .filter(|(_, count)| *count >= SCENE_MIN_LINES)
            .map(|(run, _)| run);
        let mut found: Vec<[f64; 2]> = spoken.chain(framed_runs(c, tail)).collect();
        found.sort_by(|a, b| a[0].total_cmp(&b[0]));
        for [start, end] in found {
            match out.last_mut() {
                Some([_, last]) if start <= *last => *last = last.max(end),
                _ => out.push([start, end]),
            }
        }
    }
    out
}

/// Where the film plays small over the names of `credits`.
fn framed_runs(credits: &Found, tail: &Tail) -> Vec<[f64; 2]> {
    if credits.source == SHARED_SOURCE {
        return Vec::new();
    }
    let at = |i: usize| tail.start + i as f64;
    let mut runs: Vec<(usize, usize, Vec<Framed>)> = Vec::new();
    for (i, second) in tail.seconds.iter().enumerate() {
        let Some(framed) = second.framed else {
            continue;
        };
        if at(i) < credits.span[0] || at(i) >= credits.span[1] {
            continue;
        }
        match runs.last_mut() {
            Some((_, end, seen)) if i - *end < FRAMED_GAP_SECS => {
                *end = i + 1;
                seen.push(framed);
            }
            _ => runs.push((i, i + 1, vec![framed])),
        }
    }
    runs.into_iter()
        .filter_map(|(start, end, seen)| {
            let mut moved: Vec<f32> = seen.iter().map(|f| f.moved).collect();
            moved.sort_by(f32::total_cmp);
            let named = seen.iter().filter(|f| f.named).count() as f64;
            (end - start >= FRAMED_MIN_SECS
                && seen.len() as f64 >= FRAMED_SHARE * (end - start) as f64
                && named >= NAMED_SHARE * seen.len() as f64
                && moved[moved.len() / 2] >= MIN_MOVED)
                .then(|| [at(start), at(end).min(credits.span[1])])
        })
        .collect()
}

/// The caller's candidates, and the credits a chapter is named after.
fn with_chapters(analysis: &Analysis, candidates: &[Candidate]) -> Vec<Candidate> {
    let mut out = candidates.to_vec();
    if let (_, Some(span)) = super::intro::from_chapters(&analysis.chapters) {
        out.push(Candidate {
            span,
            source: "chapters".into(),
        });
    }
    out
}

pub async fn read_tail(
    cfg: &Config,
    path: &str,
    analysis: &Analysis,
    candidates: &[Candidate],
    progress: &(dyn Fn(f32) + Send + Sync),
) -> Result<Tail, JobError> {
    let duration = analysis.duration;
    let input = cfg.path_map.rewrite(path);
    let earliest = candidates
        .iter()
        .map(|c| c.span[0] - HINT_MARGIN_SECS)
        .fold(f64::INFINITY, f64::min);
    let start = (duration * (1.0 - TAIL_SHARE))
        .max(duration - MAX_WINDOW_SECS)
        .max(duration / 2.0)
        .min(earliest)
        .max(0.0)
        .floor();
    let mut tail = Tail {
        start,
        duration,
        seconds: vec![Second::default(); (duration - start).ceil().max(0.0) as usize],
        lines: Vec::new(),
    };
    if analysis.video.is_empty() || tail.seconds.is_empty() {
        return Ok(tail);
    }

    let cues = dialogue(&cfg.ffmpeg(), &input, analysis, start).await;
    let mut cards = Cards::default();
    let mut from = start;
    while from < duration {
        let length = PIECE_SECS.min(duration - from);
        let frames = frames(&cfg.ffmpeg(), &input, from, length).await?;
        let seen: Vec<Second>;
        (seen, cards) = tokio::task::spawn_blocking(move || {
            let seen = (frames.as_chunks::<FRAME_BYTES>().0.iter())
                .map(|f| cards.read(f))
                .collect::<Result<_, _>>()?;
            Ok::<_, JobError>((seen, cards))
        })
        .await
        .map_err(|e| JobError::Invalid(e.to_string()))??;
        let first = (from - start) as usize;
        for (i, slot) in (tail.seconds[first..].iter_mut())
            .take(PIECE_SECS as usize)
            .enumerate()
        {
            let at = from + i as f64;
            *slot = Second {
                dialogue: f32::from(cues.iter().any(|c| c.0 <= at + 1.0 && at < c.1)),
                hinted: f32::from(candidates.iter().any(|c| c.span[0] <= at && at < c.span[1])),
                ..seen.get(i).copied().unwrap_or_default()
            };
        }
        from += length;
        progress(((from - start) / (duration - start)) as f32);
    }
    look_around(&mut tail.seconds);
    tail.lines = cues;
    Ok(tail)
}

fn look_around(seconds: &mut [Second]) {
    let near: Vec<(f32, f32)> = (0..seconds.len())
        .map(|i| {
            let around =
                &seconds[i.saturating_sub(NEAR_SECS)..(i + NEAR_SECS + 1).min(seconds.len())];
            let mean =
                |of: fn(&Second) -> f32| around.iter().map(of).sum::<f32>() / around.len() as f32;
            (mean(|s| s.lines), mean(|s| s.area))
        })
        .collect();
    for (s, (lines, area)) in seconds.iter_mut().zip(near) {
        s.lines_near = lines;
        s.area_near = area;
    }
}

/// Turns the tail's seconds into credits segments.
pub fn segments(
    tail: &Tail,
    weights: &[f32; FEATURES + 1],
    candidates: &[Candidate],
) -> Vec<Found> {
    let probs: Vec<f32> = tail
        .seconds
        .iter()
        .map(|s| s.probability(weights))
        .collect();
    let sure = credits_runs(&probs, SURE);
    let mut spans: Vec<(usize, usize)> = credits_runs(&probs, LIKELY)
        .into_iter()
        .filter(|&(a, b)| {
            let sure: usize = (sure.iter())
                .map(|&(c, d)| b.min(d).saturating_sub(a.max(c)))
                .sum();
            sure >= MIN_SURE_SECS
        })
        .filter_map(|(a, b)| within_text(tail, &probs, a, b))
        .filter(|(a, b)| b - a >= MIN_CREDITS_SECS)
        .chain(rhythm_runs(&tail.seconds))
        .collect();
    spans.sort_unstable();
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for (a, b) in spans {
        match merged.last_mut() {
            Some(last) if a <= last.1 + MERGE_GAP_SECS => last.1 = last.1.max(b),
            _ => merged.push((a, b)),
        }
    }

    merged
        .into_iter()
        .filter(|(a, b)| b - a <= MAX_CREDITS_SECS)
        .map(|(a, b)| {
            let start = tail.start + a as f64;
            let mut end = tail.start + b as f64;
            if end >= tail.duration - END_SLACK_SECS {
                end = tail.duration;
            }
            let source = candidates
                .iter()
                .find(|c| c.span[0] < end && start < c.span[1])
                .map_or("signal", |c| c.source.as_str());
            Found {
                span: [start, end],
                source: source.to_owned(),
                confidence: f64::from(probs[a..b].iter().sum::<f32>()) / (b - a) as f64,
            }
        })
        .collect()
}

/// The run from its first sure text to its last: the means over the seconds around carry it ten
/// seconds into the scenes before and after. One that ends with the file keeps its end.
fn within_text(tail: &Tail, probs: &[f32], a: usize, b: usize) -> Option<(usize, usize)> {
    let text = |&i: &usize| tail.seconds[i].lines > 0.0 && probs[i] >= SURE;
    let first = (a..b).find(text)?;
    let last = (a..b).rfind(text)? + 1;
    let to_the_end = tail.start + b as f64 >= tail.duration - END_SLACK_SECS;
    Some((first, if to_the_end { b } else { last }))
}

/// The stretches where names keep coming and nobody speaks. Without subtitles nothing tells them
/// from a scene in front of shop windows, so there are none.
fn rhythm_runs(seconds: &[Second]) -> Vec<(usize, usize)> {
    if seconds.iter().all(|s| s.dialogue == 0.0) {
        return Vec::new();
    }
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for (i, s) in seconds.iter().enumerate() {
        if s.lines == 0.0 || s.dialogue > 0.0 {
            continue;
        }
        match runs.last_mut() {
            Some(last) if i < last.1 + RHYTHM_GAP_SECS => last.1 = i + 1,
            _ => runs.push((i, i + 1)),
        }
    }
    runs.retain(|&(a, b)| {
        let cards = seconds[a..b].iter().filter(|s| s.card > 0.0).count();
        b - a >= RHYTHM_MIN_SECS && cards * RHYTHM_CARD_SECS >= b - a
    });
    runs
}

/// The likeliest split of the seconds into film and credits (Viterbi over the two), as the runs of
/// credits in it. A second speaks for credits from `threshold` on.
fn credits_runs(probs: &[f32], threshold: f32) -> Vec<(usize, usize)> {
    let logit = |p: f32| (p / (1.0 - p)).ln();
    let (mut film, mut credits) = (0.0f32, -SWITCH_COST);
    let mut from_credits: Vec<[bool; 2]> = Vec::with_capacity(probs.len());
    for &p in probs {
        let gain = logit(p.clamp(0.001, 0.999)) - logit(threshold);
        let (stop, start) = (credits - SWITCH_COST, film - SWITCH_COST);
        from_credits.push([stop > film, credits >= start]);
        (film, credits) = (film.max(stop), credits.max(start) + gain);
    }
    let mut on = credits > film;
    let mut runs = Vec::new();
    let mut end = probs.len();
    for i in (0..probs.len()).rev() {
        let before = from_credits[i][usize::from(on)];
        if on && !before {
            runs.push((i, end));
        } else if !on && before {
            end = i;
        }
        on = before;
    }
    if on {
        runs.push((0, end));
    }
    runs.reverse();
    runs
}

/// One picture a second, in the detector's BGR.
async fn frames(ffmpeg: &Path, input: &Path, from: f64, length: f64) -> Result<Vec<u8>, JobError> {
    let mut cmd = Command::new(ffmpeg);
    cmd.args(["-nostdin", "-hide_banner", "-loglevel", "error", "-ss"])
        .arg(from.to_string())
        .arg("-t")
        .arg(length.to_string())
        .arg("-i")
        .arg(input)
        .args([
            "-map",
            "0:v:0",
            "-an",
            "-sn",
            "-vf",
            &format!("fps=1,scale={FRAME_W}:{FRAME_H}:flags=area,format=bgr24"),
            "-f",
            "rawvideo",
            "-",
        ]);
    output(cmd).await
}

static TEXT: LazyLock<Result<Arc<TypedRunnableModel>, String>> = LazyLock::new(|| {
    let load = || -> TractResult<_> {
        // The file's own notes on sizes leave them open, which tract cannot match with fixed ones.
        tract_onnx::onnx()
            .with_ignore_value_info(true)
            .with_ignore_output_shapes(true)
            .model_for_read(&mut &include_bytes!(concat!(env!("OUT_DIR"), "/text_det.onnx"))[..])?
            .with_input_fact(0, f32::fact([1, 3, FRAME_H, FRAME_W]).into())?
            .into_optimized()?
            .into_runnable()
    };
    load().map_err(|e| format!("cannot load the text detector: {e:#}"))
});

/// Where one line of text is, in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Line {
    x: (usize, usize),
    y: (usize, usize),
    pixels: usize,
}

const GRID: usize = 8;
const GRID_W: usize = FRAME_W / GRID;
const GRID_H: usize = FRAME_H / GRID;

fn luma([b, g, r]: [u8; 3]) -> u32 {
    (u32::from(b) * 29 + u32::from(g) * 150 + u32::from(r) * 77) / 256
}

/// Where a frame shows the film made small, given the mean luma of its cells a second before. The
/// largest patch of filled cells is the picture or, when it is dark, a part of it: its box grows up
/// and to the sides until all is black around, and a picture that goes on to the frame's edges is
/// not a small one. The names come under it.
fn framed(bgr: &[u8; FRAME_BYTES], before: &mut Vec<f32>) -> Option<Framed> {
    const FILLED: usize = GRID * GRID * 3 / 4;
    const LIT: usize = 2;
    const MIN_PATCH: usize = GRID_W * GRID_H * 3 / 100;
    const MIN_SIZE: usize = GRID_W * GRID_H * 8 / 100;
    const MAX_SIZE: usize = GRID_W * GRID_H * 60 / 100;
    const SIDE_MARGIN: usize = 2;
    const ROOM_FOR_NAMES: usize = 4;
    const MIN_NAMED: usize = 4;

    let mut lit = [0usize; GRID_W * GRID_H];
    let mut means = vec![0f32; GRID_W * GRID_H];
    for (i, pixel) in bgr.as_chunks::<3>().0.iter().enumerate() {
        let cell = i / FRAME_W / GRID * GRID_W + i % FRAME_W / GRID;
        let luma = luma(*pixel);
        lit[cell] += usize::from(luma >= BLACK_LUMA);
        means[cell] += luma as f32 / (GRID * GRID) as f32;
    }
    let before = std::mem::replace(before, means.clone());

    let (size, top, bottom) = largest_patch(lit.map(|n| n >= FILLED))?;
    if size < MIN_PATCH {
        return None;
    }
    let is_lit = |x: usize, y: usize| lit[y * GRID_W + x] >= LIT;
    let mut top = top;
    let (mut left, mut right) = (0, 0);
    // Twice: what shows above can reach further to the sides.
    for _ in 0..2 {
        let column = |x: &usize| (top..bottom).any(|y| is_lit(*x, y));
        left = (0..GRID_W).find(column)?;
        right = (0..GRID_W).rfind(column)? + 1;
        top = (0..bottom).find(|&y| (left..right).any(|x| is_lit(x, y)))?;
    }
    let size = (right - left) * (bottom - top);
    if left < SIDE_MARGIN
        || right > GRID_W - SIDE_MARGIN
        || top == 0
        || bottom > GRID_H - ROOM_FOR_NAMES
        || !(MIN_SIZE..=MAX_SIZE).contains(&size)
    {
        return None;
    }
    let names = (bottom + 1..GRID_H)
        .flat_map(|y| (0..GRID_W).map(move |x| (x, y)))
        .filter(|&(x, y)| is_lit(x, y))
        .count();
    let moved: f32 = (top..bottom)
        .flat_map(|y| y * GRID_W + left..y * GRID_W + right)
        .filter_map(|i| Some((means[i] - before.get(i)?).abs()))
        .sum();
    Some(Framed {
        named: names >= MIN_NAMED,
        moved: moved / size as f32,
    })
}

/// The size of the largest patch of touching cells, and the rows it goes from and to.
fn largest_patch(mut cells: [bool; GRID_W * GRID_H]) -> Option<(usize, usize, usize)> {
    let mut best: Option<(usize, usize, usize)> = None;
    let mut todo = Vec::new();
    for at in 0..cells.len() {
        let (mut size, mut top, mut bottom) = (0, GRID_H, 0);
        todo.push(at);
        while let Some(i) = todo.pop() {
            if !std::mem::take(&mut cells[i]) {
                continue;
            }
            let (x, y) = (i % GRID_W, i / GRID_W);
            (size, top, bottom) = (size + 1, top.min(y), bottom.max(y + 1));
            todo.extend((x > 0).then(|| i - 1));
            todo.extend((x + 1 < GRID_W).then_some(i + 1));
            todo.extend((y > 0).then(|| i - GRID_W));
            todo.extend((y + 1 < GRID_H).then_some(i + GRID_W));
        }
        if size > best.map_or(0, |(size, ..)| size) {
            best = Some((size, top, bottom));
        }
    }
    best
}

/// Reads the frames in turn, and remembers where the last text was and the last frame's cells.
#[derive(Default)]
struct Cards {
    last: Vec<bool>,
    since: usize,
    cells: Vec<f32>,
}

impl Cards {
    fn read(&mut self, bgr: &[u8; FRAME_BYTES]) -> Result<Second, JobError> {
        let model = TEXT.as_ref().map_err(|e| JobError::Invalid(e.clone()))?;
        let input =
            tract_ndarray::Array4::from_shape_fn((1, 3, FRAME_H, FRAME_W), |(_, c, y, x)| {
                f32::from(bgr[(y * FRAME_W + x) * 3 + c]) / 127.5 - 1.0
            });
        let found = model
            .run(tvec!(input.into_tvalue()))
            .and_then(|out| {
                Ok(out[0]
                    .to_plain_array_view::<f32>()?
                    .iter()
                    .copied()
                    .collect())
            })
            .map_err(|e| JobError::Invalid(format!("text detector: {e:#}")))?;
        let lines = text_lines(found);

        let dark = (bgr.as_chunks::<3>().0.iter())
            .filter(|pixel| luma(**pixel) < BLACK_LUMA)
            .count();
        let area: usize = lines.iter().map(|l| l.pixels).sum();
        Ok(Second {
            black: dark as f32 / (FRAME_W * FRAME_H) as f32,
            lines: ((1.0 + lines.len() as f32).ln() / 21f32.ln()).min(1.0),
            area: (area as f32 / (FRAME_W * FRAME_H) as f32 * 10.0).min(1.0),
            card: f32::from(self.is_new(&lines)),
            framed: framed(bgr, &mut self.cells),
            ..Second::default()
        })
    }

    fn is_new(&mut self, lines: &[Line]) -> bool {
        const FORGET_SECS: usize = 12;
        const SAME_PLACE: f32 = 0.35;
        self.since += 1;
        if lines.is_empty() {
            return false;
        }
        let mut now = vec![false; GRID_W * GRID_H];
        for l in lines {
            for y in l.y.0 / GRID..l.y.1.div_ceil(GRID) {
                now[y * GRID_W + l.x.0 / GRID..y * GRID_W + l.x.1.div_ceil(GRID)].fill(true);
            }
        }
        let count = |of: fn(bool, bool) -> bool| {
            now.iter()
                .zip(&self.last)
                .filter(|(a, b)| of(**a, **b))
                .count() as f32
        };
        let new = self.last.is_empty()
            || self.since > FORGET_SECS
            || count(|a, b| a && b) < SAME_PLACE * count(|a, b| a || b);
        self.last = now;
        self.since = 0;
        new
    }
}

/// The lines in the detector's answer, a probability of text per pixel: its patches of likely
/// pixels that are long, thin and certain. Stars are too small for that, panels and windows too
/// square or too faint. Subtitles burnt into the picture are not counted when they are all there is.
fn text_lines(mut found: Vec<f32>) -> Vec<Line> {
    const TEXT: f32 = 0.3;
    const MEAN: f32 = 0.8;
    const PEAK: f32 = 0.97;
    const MIN_LENGTH: f64 = 20.0;
    const MIN_ASPECT: f64 = 2.5;
    const MAX_HEIGHT: usize = 60;
    let mut lines = Vec::new();
    let mut todo = Vec::new();
    let mut patch = Vec::new();
    for at in 0..found.len() {
        if found[at] <= TEXT {
            continue;
        }
        let (mut sum, mut peak) = (0.0, 0.0f32);
        patch.clear();
        todo.push(at);
        while let Some(i) = todo.pop() {
            if found[i] <= TEXT {
                continue;
            }
            let p = std::mem::take(&mut found[i]);
            (sum, peak) = (sum + p, peak.max(p));
            let (x, y) = (i % FRAME_W, i / FRAME_W);
            patch.push((x, y));
            todo.extend((x > 0).then(|| i - 1));
            todo.extend((x + 1 < FRAME_W).then_some(i + 1));
            todo.extend((y > 0).then(|| i - FRAME_W));
            todo.extend((y + 1 < FRAME_H).then_some(i + FRAME_W));
        }
        let mut line = Line {
            x: (FRAME_W, 0),
            y: (FRAME_H, 0),
            pixels: patch.len(),
        };
        for &(x, y) in &patch {
            line.x = (line.x.0.min(x), line.x.1.max(x + 1));
            line.y = (line.y.0.min(y), line.y.1.max(y + 1));
        }
        let (length, width) = sides(&patch);
        if sum >= MEAN * patch.len() as f32
            && peak >= PEAK
            && length >= MIN_LENGTH
            && length >= MIN_ASPECT * width
            && line.y.1 - line.y.0 <= MAX_HEIGHT
        {
            lines.push(line);
        }
    }
    let subtitle =
        |l: &Line| l.y.0 as f32 > 0.72 * FRAME_H as f32 && (l.x.0 + l.x.1).abs_diff(FRAME_W) < 50;
    if lines.iter().all(subtitle) {
        lines.clear();
    }
    lines
}

/// The length and width of the rectangle that spreads like these pixels, whatever its slant: credits
/// are also written askew.
fn sides(patch: &[(usize, usize)]) -> (f64, f64) {
    let n = patch.len() as f64;
    let mean = |of: &dyn Fn(f64, f64) -> f64| {
        (patch.iter().map(|&(x, y)| of(x as f64, y as f64))).sum::<f64>() / n
    };
    let (mx, my) = (mean(&|x, _| x), mean(&|_, y| y));
    // A pixel is a square, not a point: 1/12 is its own spread.
    let xx = mean(&|x, _| (x - mx).powi(2)) + 1.0 / 12.0;
    let yy = mean(&|_, y| (y - my).powi(2)) + 1.0 / 12.0;
    let xy = mean(&|x, y| (x - mx) * (y - my));
    let (middle, apart) = ((xx + yy) / 2.0, ((xx - yy) / 2.0).hypot(xy));
    let side = |spread: f64| (12.0 * spread.max(0.0)).sqrt();
    (side(middle + apart), side(middle - apart))
}

const TEXT_CODECS: [&str; 5] = ["subrip", "ass", "ssa", "webvtt", "mov_text"];
const IMAGE_CODECS: [&str; 3] = ["hdmv_pgs_subtitle", "dvd_subtitle", "dvb_subtitle"];

fn full_stream<'a>(analysis: &'a Analysis, codecs: &[&str]) -> Option<&'a SubtitleStream> {
    let full = |s: &&SubtitleStream| codecs.contains(&s.codec.as_str()) && !s.forced;
    (analysis.subtitles.iter().filter(full))
        .find(|s| s.default)
        .or_else(|| analysis.subtitles.iter().find(full))
}

fn text_stream(analysis: &Analysis) -> Option<&SubtitleStream> {
    full_stream(analysis, &TEXT_CODECS)
}

/// When a subtitle stream made of pictures shows something, from `start` on: what it says is not
/// read, only when. Like text, a stream that cannot be read only takes the lines away.
async fn image_lines(ffprobe: &Path, input: &Path, index: u32, start: f64) -> Vec<(f64, f64)> {
    let mut cmd = Command::new(ffprobe);
    cmd.args(["-v", "error", "-select_streams", &index.to_string()])
        .args(["-read_intervals", &format!("{start}%")])
        .args(["-show_entries", "packet=pts_time,duration_time,size"])
        .args(["-of", "csv=p=0"])
        .arg(input);
    match output(cmd).await {
        Ok(packets) => parse_packets(&String::from_utf8_lossy(&packets)),
        Err(e) => {
            tracing::warn!(stream = index, error = %e, "cannot read subtitles");
            Vec::new()
        }
    }
}

fn parse_packets(csv: &str) -> Vec<(f64, f64)> {
    /// A packet that clears the screen holds no picture (30 bytes in PGS).
    const EMPTY_BYTES: usize = 100;
    /// For the last picture of a stream that never clears it.
    const SHOWN_SECS: f64 = 3.0;
    let packets: Vec<(f64, Option<f64>, usize)> = csv
        .lines()
        .filter_map(|line| {
            let mut fields = line.split(',');
            let at = fields.next()?.parse().ok()?;
            let duration = fields.next()?.parse().ok();
            Some((at, duration, fields.next()?.parse().ok()?))
        })
        .collect();
    (packets.iter().enumerate())
        .filter(|(_, p)| p.2 > EMPTY_BYTES)
        .map(|(i, &(at, duration, _))| {
            let next = packets.get(i + 1).map(|p| p.0);
            let end = duration.map(|d| at + d).or(next);
            (at, end.unwrap_or(at + SHOWN_SECS))
        })
        .collect()
}

/// The spans of the tail's lines of dialogue, from one text subtitle stream, the default one first:
/// every full stream times the same lines, and each read goes through the whole tail. A stream that
/// cannot be read only takes the lines away: subtitles are a hint, never needed.
async fn dialogue(ffmpeg: &Path, input: &Path, analysis: &Analysis, start: f64) -> Vec<(f64, f64)> {
    let Some(s) = text_stream(analysis) else {
        return Vec::new();
    };
    let mut cmd = Command::new(ffmpeg);
    cmd.args(["-nostdin", "-hide_banner", "-loglevel", "error", "-ss"])
        .arg(start.to_string())
        .arg("-i")
        .arg(input)
        .arg("-map")
        .arg(format!("0:{}", s.index))
        .args(["-f", "webvtt", "-"]);
    match output(cmd).await {
        Ok(vtt) => parse_dialogue(&String::from_utf8_lossy(&vtt))
            .into_iter()
            .map(|(a, b)| (a + start, b + start))
            .collect(),
        Err(e) => {
            tracing::warn!(stream = s.index, error = %e, "cannot read subtitles");
            Vec::new()
        }
    }
}

fn parse_dialogue(vtt: &str) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    let mut lines = vtt.lines();
    while let Some(line) = lines.next() {
        let Some((a, b)) = line.split_once(" --> ") else {
            continue;
        };
        let (Some(a), Some(b)) = (
            vtt_time(a),
            vtt_time(b.split_whitespace().next().unwrap_or("")),
        ) else {
            continue;
        };
        let text: String = lines
            .by_ref()
            .take_while(|l| !l.trim().is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        if is_dialogue(&text) {
            out.push((a, b));
        }
    }
    out
}

fn vtt_time(s: &str) -> Option<f64> {
    let mut secs = 0.0;
    for part in s.trim().split(':') {
        secs = secs * 60.0 + part.parse::<f64>().ok()?;
    }
    Some(secs)
}

/// Whether a cue is someone speaking: lyrics between music notes and bracketed sound tags are not.
fn is_dialogue(text: &str) -> bool {
    let trimmed = text.trim();
    let note = |c: char| matches!(c, '♪' | '♫' | '#');
    if trimmed.starts_with(note) || trimmed.ends_with(note) {
        return false;
    }
    let mut plain = String::new();
    let mut depth = 0;
    for c in text.chars() {
        match c {
            '<' | '{' | '[' | '(' => depth += 1,
            '>' | '}' | ']' | ')' => depth = (depth - 1).max(0),
            _ if depth == 0 => plain.push(c),
            _ => {}
        }
    }
    plain
        .chars()
        .any(|c| c.is_alphanumeric() && !matches!(c, '♪' | '♫' | '#'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tail(mut seconds: Vec<Second>) -> Tail {
        look_around(&mut seconds);
        Tail {
            start: 1000.0,
            duration: 1000.0 + seconds.len() as f64,
            seconds,
            lines: Vec::new(),
        }
    }

    fn film() -> Second {
        Second {
            black: 0.2,
            dialogue: 1.0,
            ..Second::default()
        }
    }

    fn rolling() -> Second {
        Second {
            black: 0.9,
            lines: 0.8,
            area: 0.8,
            ..Second::default()
        }
    }

    /// Names over pictures: a card of one or two lines for three seconds, then none for two.
    fn names(secs: usize) -> Vec<Second> {
        (0..secs)
            .map(|i| Second {
                black: 0.2,
                lines: if i % 5 < 3 { 0.23 } else { 0.0 },
                area: if i % 5 < 3 { 0.05 } else { 0.0 },
                card: f32::from(i % 5 == 0),
                ..Second::default()
            })
            .collect()
    }

    fn spans(seconds: Vec<Second>) -> Vec<[f64; 2]> {
        segments(&tail(seconds), &WEIGHTS, &[])
            .iter()
            .map(|f| f.span)
            .collect()
    }

    #[test]
    fn credits_running_to_the_end_reach_it() {
        let found = spans([vec![film(); 60], vec![rolling(); 120]].concat());
        assert_eq!(found, [[1060.0, 1180.0]]);
    }

    #[test]
    fn a_scene_between_two_credits_splits_them() {
        let found = spans(
            [
                vec![film(); 30],
                vec![rolling(); 60],
                vec![film(); 40],
                vec![rolling(); 30],
                vec![film(); 20],
            ]
            .concat(),
        );
        assert_eq!(found, [[1030.0, 1090.0], [1130.0, 1160.0]]);
    }

    #[test]
    fn a_short_title_card_is_not_credits() {
        let found = spans([vec![film(); 60], vec![rolling(); 8], vec![film(); 60]].concat());
        assert!(found.is_empty(), "{found:?}");
    }

    #[test]
    fn names_over_pictures_are_credits_when_nobody_speaks() {
        let silent = [vec![film(); 60], names(90), vec![film(); 60]].concat();
        assert_eq!(spans(silent.clone()), [[1060.0, 1148.0]]);

        let mut spoken = silent.clone();
        spoken[60..150].iter_mut().for_each(|s| s.dialogue = 1.0);
        assert!(spans(spoken).is_empty());

        let mut same_sign = silent.clone();
        same_sign.iter_mut().for_each(|s| s.card = 0.0);
        assert!(spans(same_sign).is_empty());

        let mut no_subtitles = silent;
        no_subtitles.iter_mut().for_each(|s| s.dialogue = 0.0);
        assert!(spans(no_subtitles).is_empty());
    }

    #[test]
    fn a_hint_names_its_source() {
        let hint = [Candidate {
            span: [1058.0, 1120.0],
            source: "chapters".into(),
        }];
        let s = [vec![film(); 60], vec![rolling(); 60]].concat();
        let found = segments(&tail(s), &WEIGHTS, &hint);
        assert_eq!(found[0].source, "chapters");
    }

    fn credits_at(start: f64, end: f64) -> Found {
        Found {
            span: [start, end],
            source: "signal".into(),
            confidence: 0.9,
        }
    }

    #[test]
    fn people_speaking_under_the_names_are_a_scene() {
        let credits = [credits_at(198.0, 225.7)];
        let lines = [
            (191.9, 193.7),
            (193.9, 197.9),
            (199.1, 201.1),
            (201.3, 203.7),
            (212.9, 214.9),
            (219.5, 220.5),
        ];
        assert_eq!(scenes(&credits, &spoken(&lines)), [[199.1, 220.5]]);
        assert!(scenes(&[], &spoken(&lines)).is_empty());
    }

    #[test]
    fn the_credits_of_the_subtitles_are_not_a_scene() {
        let credits = [credits_at(100.0, 400.0)];
        assert!(scenes(&credits, &spoken(&[(390.0, 392.0), (392.0, 395.0)])).is_empty());
        let at_once = [
            (390.0, 395.0),
            (390.0, 395.0),
            (391.0, 395.0),
            (391.0, 395.0),
        ];
        assert!(scenes(&credits, &spoken(&at_once)).is_empty());
        let apart = [(110.0, 112.0), (200.0, 202.0), (300.0, 302.0)];
        assert!(scenes(&credits, &spoken(&apart)).is_empty());
    }

    fn spoken(lines: &[(f64, f64)]) -> Tail {
        Tail {
            lines: lines.to_vec(),
            ..tail(Vec::new())
        }
    }

    const SMALL: Second = Second {
        framed: Some(Framed {
            named: true,
            moved: 5.0,
        }),
        ..NOTHING
    };
    const NOTHING: Second = Second {
        black: 1.0,
        lines: 0.0,
        area: 0.0,
        lines_near: 0.0,
        area_near: 0.0,
        card: 0.0,
        dialogue: 0.0,
        hinted: 0.0,
        framed: None,
    };

    #[test]
    fn the_film_playing_small_over_the_names_is_a_scene_even_silent() {
        let blink = [vec![SMALL; 6], vec![NOTHING; 2]].concat();
        let t = tail([vec![SMALL; 10], blink, vec![SMALL; 12], vec![NOTHING; 10]].concat());
        let credits = [credits_at(1005.0, 1040.0)];
        assert_eq!(scenes(&credits, &t), [[1005.0, 1030.0]]);
    }

    #[test]
    fn a_scene_both_seen_and_heard_is_one() {
        let mut t = tail([vec![SMALL; 20], vec![NOTHING; 20]].concat());
        t.lines = vec![(1004.0, 1006.0), (1010.0, 1011.0), (1019.0, 1022.5)];
        let credits = [credits_at(1000.0, 1040.0)];
        assert_eq!(scenes(&credits, &t), [[1000.0, 1022.5]]);
    }

    #[test]
    fn what_is_small_but_no_scene() {
        let none = |second: Second, secs: usize, source: &str| {
            let credits = [Found {
                source: source.into(),
                ..credits_at(1000.0, 1040.0)
            }];
            let t = tail([vec![second; secs], vec![NOTHING; 40 - secs]].concat());
            scenes(&credits, &t).is_empty()
        };
        let small = |named, moved| Second {
            framed: Some(Framed { named, moved }),
            ..NOTHING
        };
        assert!(!none(SMALL, 20, "signal"));
        assert!(none(SMALL, 6, "signal"), "a few logos");
        assert!(none(small(true, 0.2), 20, "signal"), "a photo");
        assert!(none(small(false, 5.0), 20, "signal"), "no names");
        assert!(
            none(SMALL, 20, "fingerprint"),
            "an ending every episode has"
        );
        let flashes = tail([SMALL, NOTHING, NOTHING].repeat(10));
        assert!(scenes(&[credits_at(1000.0, 1030.0)], &flashes).is_empty());
    }

    /// Black, with each rectangle of cells filled in this luma.
    fn frame(cells: &[([usize; 4], u8)]) -> Box<[u8; FRAME_BYTES]> {
        let mut bgr: Box<[u8; FRAME_BYTES]> =
            vec![0; FRAME_BYTES].into_boxed_slice().try_into().unwrap();
        for ([x0, y0, x1, y1], luma) in cells {
            for y in y0 * GRID..y1 * GRID {
                bgr[(y * FRAME_W + x0 * GRID) * 3..(y * FRAME_W + x1 * GRID) * 3].fill(*luma);
            }
        }
        bgr
    }

    #[test]
    fn a_small_picture_over_names_is_framed() {
        let names = ([20, 26, 40, 28], 200);
        let mut before = Vec::new();
        framed(&frame(&[([6, 2, 54, 21], 80), names]), &mut before);
        let now = framed(&frame(&[([6, 2, 54, 21], 100), names]), &mut before);
        assert_eq!(
            now,
            Some(Framed {
                named: true,
                moved: 20.0
            })
        );
        let alone = framed(&frame(&[([6, 2, 54, 21], 100)]), &mut before);
        assert_eq!(
            alone,
            Some(Framed {
                named: false,
                moved: 0.0
            })
        );
    }

    #[test]
    fn a_picture_with_light_around_it_is_not_framed() {
        let is = |cells: &[([usize; 4], u8)]| framed(&frame(cells), &mut Vec::new()).is_some();
        assert!(is(&[([6, 2, 54, 21], 80)]));
        assert!(!is(&[([0, 0, 60, 36], 80)]), "the whole frame");
        assert!(!is(&[([0, 4, 60, 32], 80)]), "a wide film");
        assert!(!is(&[([8, 0, 52, 36], 80)]), "an old square one");
        assert!(!is(&[([8, 0, 52, 20], 80)]), "against the top");
        assert!(!is(&[([28, 4, 38, 12], 80)]), "a small logo");
        assert!(!is(&[([2, 1, 58, 32], 80)]), "nearly the whole frame");
        let lamp = ([1, 10, 2, 11], 60);
        assert!(!is(&[([20, 4, 40, 21], 80), lamp]), "a dark room");
        assert!(!is(&[]));
    }

    #[test]
    fn a_picture_subtitle_lasts_until_the_next_packet() {
        let csv = "197.946000,N/A,30\n199.114000,N/A,4144\n201.116000,N/A,30\n\
                   201.300000,1.500000,3681\n219.500000,N/A,2982\n";
        assert_eq!(
            parse_packets(csv),
            [(199.114, 201.116), (201.3, 202.8), (219.5, 222.5)]
        );
    }

    fn answer(patches: &[(std::ops::Range<usize>, std::ops::Range<usize>)]) -> Vec<f32> {
        let mut p = vec![0.0; FRAME_W * FRAME_H];
        for (xs, ys) in patches {
            for y in ys.clone() {
                p[y * FRAME_W + xs.start..y * FRAME_W + xs.end].fill(1.0);
            }
        }
        p
    }

    #[test]
    fn each_patch_of_text_is_a_line() {
        let name = (100..200, 100..110);
        let subtitle = (140..340, 250..262);
        let picture = (0..300, 20..90);
        assert_eq!(
            text_lines(answer(&[name.clone(), subtitle.clone(), picture])).len(),
            2
        );
        assert_eq!(
            text_lines(answer(&[name])),
            [Line {
                x: (100, 200),
                y: (100, 110),
                pixels: 1000
            }]
        );
        assert!(text_lines(answer(&[subtitle])).is_empty());
        let star = (50..60, 50..54);
        let window = (300..330, 100..130);
        assert!(text_lines(answer(&[star, window])).is_empty());
    }

    #[test]
    fn the_sides_of_a_slanted_line_are_its_own() {
        let askew: Vec<_> = (0..100)
            .flat_map(|x| (0..8).map(move |y| (x, y + x / 2)))
            .collect();
        let (length, width) = sides(&askew);
        assert!((110.0..114.0).contains(&length), "{length}");
        assert!((6.0..9.0).contains(&width), "{width}");
    }

    #[test]
    fn text_in_the_same_place_is_the_same_card() {
        let mut cards = Cards::default();
        let here = text_lines(answer(&[(100..200, 100..110)]));
        let there = text_lines(answer(&[(300..400, 200..210)]));
        assert!(cards.is_new(&here));
        assert!(!cards.is_new(&here));
        assert!(!cards.is_new(&[]));
        assert!(cards.is_new(&there));
    }

    #[test]
    fn the_detector_finds_nothing_on_a_black_frame() {
        let frame = [0u8; FRAME_BYTES];
        let s = Cards::default().read(&frame).unwrap();
        assert_eq!((s.black, s.lines, s.card), (1.0, 0.0, 0.0));
    }

    #[test]
    fn music_and_sound_tags_are_not_dialogue() {
        let vtt = "WEBVTT\n\n00:01:00.000 --> 00:01:02.000\n♪ la la ♪\n\n\
                   00:01:03.000 --> 00:01:04.000\n[door slams]\n\n\
                   00:01:05.500 --> 00:01:07.000\n<i>Where are you?</i>\n";
        assert!(!is_dialogue("♪ ♪"));
        assert_eq!(parse_dialogue(vtt), vec![(65.5, 67.0)]);
    }
}
