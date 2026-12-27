use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde::Serialize;
use tokio::process::Command;

use super::pictures::{Pictures, shown_from, shown_until};
use super::{JobError, output};
use crate::analysis::{Analysis, Chapter};
use crate::config::Config;

// Chromaprint hashes 4096 samples of 11025 Hz audio with a two thirds overlap.
const ITEM_SECS: f64 = 1365.0 / 11025.0;
/// A season premiere's cold open can run past ten minutes (For All Mankind S02E01: 10:19).
const HEAD_WINDOW_SECS: f64 = 1200.0;
const TAIL_WINDOW_SECS: f64 = 600.0;
const MIN_SHARED_SECS: f64 = 15.0;
const MAX_BIT_ERRORS: u32 = 6;
const MAX_GAP_SECS: f64 = 3.5;
const SHIFTS_TRIED: usize = 16;
/// Values this common are silence or a drone: they vote for every shift and align nothing.
const MAX_POSITIONS_PER_VALUE: usize = 20;
/// Under this share of distinct values, a match is silence shared by both files, not a segment.
const MIN_DISTINCT_SHARE: f64 = 0.25;
/// Chance matches measured on 170 episodes reach 59 %.
const LONE_PAIR_MATCH_SHARE: f64 = 0.7;
/// Two files alike over this much of what was read are one episode under two numbers.
const DUPLICATE_SHARE: f64 = 0.9;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Chapters,
    Fingerprint,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Markers {
    pub path: String,
    pub intro: Option<[f64; 2]>,
    pub credits: Option<[f64; 2]>,
    /// Where the intro comes from.
    pub source: Option<Source>,
    pub credits_source: Option<Source>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Opening,
    Ending,
}

/// Chapter names, longest first: "Générique de fin" is an ending though "générique" alone opens.
const NAMES: [(&str, Part); 31] = [
    ("générique de fin", Part::Ending),
    ("generique de fin", Part::Ending),
    ("générique de début", Part::Opening),
    ("generique de debut", Part::Opening),
    ("créditos finales", Part::Ending),
    ("creditos finales", Part::Ending),
    ("créditos iniciales", Part::Opening),
    ("titoli di coda", Part::Ending),
    ("titoli di testa", Part::Opening),
    ("opening credits", Part::Opening),
    ("end credits", Part::Ending),
    ("closing credits", Part::Ending),
    ("end titles", Part::Ending),
    ("napisy końcowe", Part::Ending),
    ("op", Part::Opening),
    ("opening", Part::Opening),
    ("intro", Part::Opening),
    ("vorspann", Part::Opening),
    ("générique", Part::Opening),
    ("generique", Part::Opening),
    ("オープニング", Part::Opening),
    ("ed", Part::Ending),
    ("ending", Part::Ending),
    ("credits", Part::Ending),
    ("closing", Part::Ending),
    ("outro", Part::Ending),
    ("abspann", Part::Ending),
    ("nachspann", Part::Ending),
    ("aftiteling", Part::Ending),
    ("créditos", Part::Ending),
    ("エンディング", Part::Ending),
];

/// Which part of an episode a chapter title names, if any: its words, lowercased and without a
/// trailing number ("ED1"), hold one of `NAMES` as a run of whole words.
fn part(title: &str) -> Option<Part> {
    let lower = title.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .map(|word| word.trim_end_matches(|c: char| c.is_ascii_digit()))
        .filter(|word| !word.is_empty())
        .collect();
    NAMES.iter().find_map(|(name, part)| {
        let name: Vec<&str> = name.split(' ').collect();
        words
            .windows(name.len())
            .any(|w| w == name.as_slice())
            .then_some(*part)
    })
}

fn span(c: &Chapter) -> Option<[f64; 2]> {
    (c.end > c.start).then_some([c.start, c.end])
}

/// Chapter markers: the first opening, and the last ending.
pub fn from_chapters(chapters: &[Chapter]) -> (Option<[f64; 2]>, Option<[f64; 2]>) {
    let opening = |c: &&Chapter| part(&c.title) == Some(Part::Opening);
    let ending = |c: &&Chapter| part(&c.title) == Some(Part::Ending);
    (
        chapters.iter().find(opening).and_then(span),
        chapters.iter().rev().find(ending).and_then(span),
    )
}

/// Longest run of `a` that matches `b` at one shift, as item ranges in each.
pub fn shared_segment(
    a: &[u32],
    b: &[u32],
) -> Option<(std::ops::Range<usize>, std::ops::Range<usize>)> {
    let mut positions: HashMap<u32, Vec<usize>> = HashMap::new();
    for (i, v) in a.iter().enumerate() {
        positions.entry(*v).or_default().push(i);
    }
    let mut votes: HashMap<isize, u32> = HashMap::new();
    for (j, v) in b.iter().enumerate() {
        let Some(list) = positions
            .get(v)
            .filter(|l| l.len() <= MAX_POSITIONS_PER_VALUE)
        else {
            continue;
        };
        for i in list {
            *votes.entry(*i as isize - j as isize).or_default() += 1;
        }
    }
    let mut shifts: Vec<(isize, u32)> = votes.into_iter().collect();
    shifts.sort_unstable_by_key(|(shift, count)| (std::cmp::Reverse(*count), *shift));

    let min_len = (MIN_SHARED_SECS / ITEM_SECS) as usize;
    let max_gap = (MAX_GAP_SECS / ITEM_SECS) as usize;
    let mut best: Option<(usize, usize, isize)> = None;
    for (shift, _) in shifts.into_iter().take(SHIFTS_TRIED) {
        let first = shift.max(0) as usize;
        let last = a.len().min((b.len() as isize + shift).max(0) as usize);
        let mut run: Option<(usize, usize)> = None;
        for i in first..last {
            let j = (i as isize - shift) as usize;
            if (a[i] ^ b[j]).count_ones() > MAX_BIT_ERRORS {
                continue;
            }
            run = match run {
                Some((start, end)) if i - end <= max_gap => Some((start, i)),
                _ => Some((i, i)),
            };
            if let Some((start, end)) = run {
                let len = end + 1 - start;
                if best.is_none_or(|(s, e, _)| len > e + 1 - s) && varied(&a[start..=end]) {
                    best = Some((start, end, shift));
                }
            }
        }
    }
    best.filter(|(s, e, _)| e + 1 - s >= min_len)
        .map(|(s, e, shift)| {
            (
                s..e + 1,
                (s as isize - shift) as usize..(e as isize - shift) as usize + 1,
            )
        })
}

fn varied(items: &[u32]) -> bool {
    let mut sorted = items.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    sorted.len() as f64 >= items.len() as f64 * MIN_DISTINCT_SHARE
}

type Prints = [Option<Vec<u32>>];
type Span = std::ops::Range<usize>;

fn seconds(span: &Span) -> [f64; 2] {
    [span.start as f64 * ITEM_SECS, span.end as f64 * ITEM_SECS]
}

/// A segment one episode shares with another.
#[derive(Debug, Clone)]
struct Shared {
    span: Span,
    with: usize,
    /// How many items later than in the other one it comes.
    later: isize,
}

/// For each fingerprint, the segments it shares with the others, longest first.
fn shared_spans(prints: &Prints) -> Vec<Vec<Shared>> {
    let mut spans = vec![Vec::new(); prints.len()];
    for (i, a) in prints.iter().enumerate() {
        let Some(a) = a else { continue };
        for (j, b) in prints.iter().enumerate().skip(i + 1) {
            let Some(b) = b else { continue };
            if let Some((ra, rb)) = shared_segment(a, b) {
                let [for_a, for_b] = both_ways(i, ra, j, rb);
                spans[i].push(for_a);
                spans[j].push(for_b);
            }
        }
    }
    for list in &mut spans {
        list.sort_by_key(|s| std::cmp::Reverse(s.span.len()));
    }
    spans
}

fn both_ways(i: usize, a: Span, j: usize, b: Span) -> [Shared; 2] {
    let later = a.start as isize - b.start as isize;
    [(a, j, later), (b, i, -later)].map(|(span, with, later)| Shared { span, with, later })
}

/// What a season shares, in one of its episodes.
#[derive(Debug, Clone, PartialEq)]
struct Segment {
    span: [f64; 2],
    /// The episodes that share it, and how many seconds later than in each it comes.
    with: Vec<(usize, f64)>,
}

/// For each fingerprint, the longest segment two other episodes share with it. One pair proves
/// nothing in a season, where two episodes can hold the same song or be the same file under two
/// numbers.
fn season_segments(prints: &Prints) -> Vec<Option<Segment>> {
    let readable: Vec<usize> = (0..prints.len()).filter(|i| prints[*i].is_some()).collect();
    if let [i, j] = readable[..] {
        let mut found = vec![None; prints.len()];
        if let (Some(a), Some(b)) = (&prints[i], &prints[j])
            && let Some((ra, rb)) = lone_pair_segment(a, b)
        {
            let [for_a, for_b] = both_ways(i, ra, j, rb);
            found[i] = Some(segment(&for_a.span, std::slice::from_ref(&for_a)));
            found[j] = Some(segment(&for_b.span, std::slice::from_ref(&for_b)));
        }
        return found;
    }
    shared_spans(prints)
        .iter()
        .map(|shared| {
            shared
                .iter()
                .enumerate()
                .find(|(at, s)| {
                    shared
                        .iter()
                        .enumerate()
                        .any(|(other, o)| other != *at && covers_half(&o.span, &s.span))
                })
                .map(|(_, s)| segment(&s.span, shared))
        })
        .collect()
}

/// The segment over `span`, with the episodes sharing about that: one that shares much more is the
/// same episode under another number, and would share the scene before an intro too.
fn segment(span: &Span, shared: &[Shared]) -> Segment {
    Segment {
        span: seconds(span),
        with: (shared.iter())
            .filter(|s| covers_half(&s.span, span) && covers_half(span, &s.span))
            .map(|s| (s.with, s.later as f64 * ITEM_SECS))
            .collect(),
    }
}

fn covers_half(other: &Span, span: &Span) -> bool {
    let shared = other
        .end
        .min(span.end)
        .saturating_sub(other.start.max(span.start));
    shared * 2 >= span.len()
}

/// The segment of a season of two episodes, where no third one can confirm it.
fn lone_pair_segment(a: &[u32], b: &[u32]) -> Option<(Span, Span)> {
    let (ra, rb) = shared_segment(a, b)?;
    let window = a.len().min(b.len()) as f64;
    if ra.len() as f64 >= window * DUPLICATE_SHARE {
        return None;
    }
    let matching = a[ra.clone()]
        .iter()
        .zip(&b[rb.clone()])
        .filter(|(x, y)| (*x ^ *y).count_ones() <= MAX_BIT_ERRORS)
        .count();
    (matching as f64 >= ra.len() as f64 * LONE_PAIR_MATCH_SHARE).then_some((ra, rb))
}

async fn fingerprint(
    ffmpeg: &Path,
    input: &Path,
    start: f64,
    length: f64,
) -> Result<Vec<u32>, JobError> {
    let mut cmd = Command::new(ffmpeg);
    cmd.args(["-nostdin", "-hide_banner", "-loglevel", "error", "-ss"])
        .arg(start.to_string())
        .arg("-t")
        .arg(length.to_string())
        .arg("-i")
        .arg(input)
        .args([
            "-map",
            "0:a:0",
            // The chromaprint muxer refuses more than two channels.
            "-ac",
            "2",
            "-f",
            "chromaprint",
            "-fp_format",
            "raw",
            "-",
        ]);
    Ok(output(cmd)
        .await?
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| u32::from_le_bytes(*c))
        .collect())
}

async fn window(
    cfg: &Config,
    inputs: &[Option<(std::path::PathBuf, f64)>],
    tail: bool,
    read: &(dyn Fn() + Sync),
) -> Vec<(f64, Option<Vec<u32>>)> {
    let mut out = Vec::with_capacity(inputs.len());
    for input in inputs {
        let Some((path, duration)) = input else {
            out.push((0.0, None));
            read();
            continue;
        };
        // Half the file at most, so a short episode's credits can't pass for its intro.
        let window = if tail {
            TAIL_WINDOW_SECS
        } else {
            HEAD_WINDOW_SECS
        };
        let length = window.min(duration / 2.0);
        let start = if tail { duration - length } else { 0.0 };
        let print = match fingerprint(&cfg.ffmpeg(), path, start, length).await {
            Ok(print) => Some(print),
            Err(e) => {
                tracing::warn!(path = %path.display(), error = %e, "fingerprint failed");
                None
            }
        };
        out.push((start, print));
        read();
    }
    out
}

fn shared_at(window: &[(f64, Option<Vec<u32>>)]) -> Vec<Option<Segment>> {
    let prints: Vec<Option<Vec<u32>>> = window.iter().map(|(_, p)| p.clone()).collect();
    season_segments(&prints)
        .into_iter()
        .zip(window)
        .map(|(found, (start, _))| {
            found.map(|mut s| {
                s.span = s.span.map(|at| at + start);
                for (with, later) in &mut s.with {
                    *later += start - window[*with].0;
                }
                s
            })
        })
        .collect()
}

type Shown = fn(f64, &Pictures, &[(f64, &Pictures)]) -> f64;

/// Narrows each wanted segment to where the title sequence shows. An episode whose pictures can't
/// be read keeps the ends its sound gives.
async fn show_from_pictures(
    cfg: &Config,
    inputs: &[Option<(std::path::PathBuf, f64)>],
    heads: &mut [Option<Segment>],
    wanted: &[bool],
) {
    let mut read: Vec<bool> = wanted.to_vec();
    read.resize(heads.len(), false);
    for (head, _) in heads.iter().zip(wanted).filter(|(_, wanted)| **wanted) {
        for (with, _) in head.iter().flat_map(|h| &h.with) {
            read[*with] = true;
        }
    }
    let ffmpeg = cfg.ffmpeg();
    let mut starts: Vec<Option<Pictures>> = Vec::with_capacity(heads.len());
    let mut ends: Vec<Option<Pictures>> = Vec::with_capacity(heads.len());
    for ((input, head), read) in inputs.iter().zip(heads.iter()).zip(read) {
        let (Some((path, _)), Some(head), true) = (input, head, read) else {
            starts.push(None);
            ends.push(None);
            continue;
        };
        let warn = |e: &JobError| {
            tracing::warn!(path = %path.display(), error = %e, "cannot read an intro's pictures");
        };
        let [start, end] = head.span;
        let start = Pictures::around_start(&ffmpeg, path, start).await;
        let end = Pictures::around_end(&ffmpeg, path, end).await;
        starts.push(start.inspect_err(warn).ok());
        ends.push(end.inspect_err(warn).ok());
    }
    for (i, head) in heads.iter_mut().enumerate() {
        let Some(head) = head else { continue };
        let [start, end] = head.span;
        let shown = [
            (start, &starts, shown_from as Shown),
            (end, &ends, shown_until),
        ]
        .map(|(at, pictures, shown)| {
            let Some(own) = &pictures[i] else { return at };
            let others: Vec<(f64, &Pictures)> = (head.with.iter())
                .filter_map(|(with, later)| Some((*later, pictures[*with].as_ref()?)))
                .collect();
            shown(at, own, &others)
        });
        if shown[0] < shown[1] {
            head.span = shown;
        }
    }
}

/// A season's markers, in the order of `paths`. A file that can't be read gets no markers and
/// doesn't cost the others theirs: Streamline sends the season again when an episode changes.
/// `references` are compared with like `paths` but get no markers; `analyses` covers `paths` then
/// `references`.
pub async fn run(
    cfg: &Config,
    paths: &[String],
    references: &[String],
    analyses: &[Option<Analysis>],
    progress: &(dyn Fn(f32) + Send + Sync),
) -> Vec<Markers> {
    let mut markers: Vec<Markers> = paths
        .iter()
        .zip(analyses)
        .map(|(path, analysis)| {
            let (intro, credits) = analysis
                .as_ref()
                .map_or((None, None), |a| from_chapters(&a.chapters));
            Markers {
                path: path.clone(),
                source: intro.map(|_| Source::Chapters),
                credits_source: credits.map(|_| Source::Chapters),
                intro,
                credits,
            }
        })
        .collect();
    if paths.len() + references.len() < 2 {
        return markers;
    }
    let inputs: Vec<Option<(std::path::PathBuf, f64)>> = paths
        .iter()
        .chain(references)
        .zip(analyses)
        .map(|(path, a)| {
            let a = a.as_ref().filter(|a| !a.audio.is_empty())?;
            Some((cfg.path_map.rewrite(path), a.duration))
        })
        .collect();
    // A season is one job of ten minutes and more: without a share per window read, whoever
    // watches a scan sees nothing move until the last episode.
    let windows = (inputs.len() * 2) as f32;
    let done = AtomicUsize::new(0);
    let read = || progress((done.fetch_add(1, Ordering::Relaxed) + 1) as f32 / windows);
    let mut heads = shared_at(&window(cfg, &inputs, false, &read).await);
    let wanted: Vec<bool> = markers.iter().map(|m| m.intro.is_none()).collect();
    show_from_pictures(cfg, &inputs, &mut heads, &wanted).await;
    let tails = shared_at(&window(cfg, &inputs, true, &read).await);
    for ((m, head), tail) in markers.iter_mut().zip(heads).zip(tails) {
        if m.intro.is_none() && head.is_some() {
            m.intro = head.map(|h| h.span);
            m.source = Some(Source::Fingerprint);
        }
        if m.credits.is_none() && tail.is_some() {
            m.credits = tail.map(|t| t.span);
            m.credits_source = Some(Source::Fingerprint);
        }
    }
    markers
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chapter(start: f64, end: f64, title: &str) -> Chapter {
        Chapter {
            start,
            end,
            title: title.into(),
        }
    }

    /// Hash-like values, different for every seed and position.
    fn noise(seed: u32, len: usize) -> Vec<u32> {
        (0..len as u32)
            .map(|i| {
                (i.wrapping_add(seed.wrapping_mul(7_919)))
                    .wrapping_mul(2_654_435_761)
                    .rotate_left(13)
            })
            .collect()
    }

    fn secs(s: f64) -> usize {
        (s / ITEM_SECS) as usize
    }

    #[test]
    fn chapter_names_pick_the_opening_and_the_last_ending() {
        let list = [
            chapter(0.0, 60.0, "Cold open"),
            chapter(60.0, 150.0, "OP"),
            chapter(150.0, 1200.0, "Part A"),
            chapter(1200.0, 1290.0, "ED1"),
            chapter(1290.0, 1300.0, "Preview"),
        ];
        assert_eq!(
            from_chapters(&list),
            (Some([60.0, 150.0]), Some([1200.0, 1290.0]))
        );
        let words = [
            chapter(0.0, 90.0, "Opening Credits"),
            chapter(90.0, 95.0, "Chapter 2"),
            chapter(95.0, 99.0, "End Credits"),
        ];
        assert_eq!(
            from_chapters(&words),
            (Some([0.0, 90.0]), Some([95.0, 99.0]))
        );
        assert_eq!(
            from_chapters(&[chapter(0.0, 10.0, "Stopover"), chapter(10.0, 20.0, "Edge")]),
            (None, None)
        );
    }

    #[test]
    fn chapter_names_in_other_languages() {
        let french = [
            chapter(0.0, 80.0, "Générique"),
            chapter(80.0, 1300.0, "Épisode"),
            chapter(1300.0, 1380.0, "Générique de fin"),
        ];
        assert_eq!(
            from_chapters(&french),
            (Some([0.0, 80.0]), Some([1300.0, 1380.0]))
        );
        let others = [
            chapter(0.0, 10.0, "Vorspann"),
            chapter(5000.0, 5400.0, "Abspann"),
            chapter(5400.0, 5500.0, "Titoli di coda"),
        ];
        assert_eq!(
            from_chapters(&others),
            (Some([0.0, 10.0]), Some([5400.0, 5500.0]))
        );
    }

    #[test]
    fn finds_a_segment_shared_at_different_positions() {
        let theme = noise(1, secs(90.0));
        let a = [noise(2, secs(60.0)), theme.clone(), noise(3, secs(200.0))].concat();
        let b = [noise(4, secs(5.0)), theme, noise(5, secs(300.0))].concat();
        let (ra, rb) = shared_segment(&a, &b).expect("shared");
        assert_eq!(ra, secs(60.0)..secs(60.0) + secs(90.0));
        assert_eq!(rb, secs(5.0)..secs(5.0) + secs(90.0));
    }

    #[test]
    fn tolerates_flipped_bits_and_short_gaps() {
        let theme = noise(1, secs(60.0));
        let mut other = theme.clone();
        for (i, v) in other.iter_mut().enumerate() {
            if i % 3 != 0 {
                *v ^= 0b101;
            }
            if (secs(20.0)..secs(22.0)).contains(&i) {
                *v = !*v;
            }
        }
        let (ra, _) = shared_segment(&theme, &other).expect("shared");
        assert_eq!(ra.len(), theme.len());
    }

    #[test]
    fn ignores_unrelated_audio_short_matches_and_shared_silence() {
        assert_eq!(
            shared_segment(&noise(1, secs(120.0)), &noise(2, secs(120.0))),
            None
        );
        let brief = noise(3, secs(10.0));
        let a = [noise(4, secs(50.0)), brief.clone(), noise(5, secs(50.0))].concat();
        let b = [noise(6, secs(70.0)), brief, noise(7, secs(30.0))].concat();
        assert_eq!(shared_segment(&a, &b), None);
        let silence = vec![0u32; secs(60.0)];
        assert_eq!(shared_segment(&silence, &silence), None);
    }

    #[test]
    fn a_missing_file_gets_none() {
        let theme = noise(1, secs(40.0));
        let a = [noise(2, secs(30.0)), theme.clone(), noise(3, secs(100.0))].concat();
        let b = [theme.clone(), noise(4, secs(100.0))].concat();
        let found = season_spans(&[Some(a), None, Some(b)]);
        let [start, end] = found[0].expect("a");
        assert!(
            (start - 30.0).abs() < 0.2 && (end - 70.0).abs() < 0.2,
            "{start} {end}"
        );
        assert_eq!(found[1], None);
        let [start, _] = found[2].expect("b");
        assert!(start.abs() < 0.2, "{start}");
    }

    fn season_spans(prints: &Prints) -> Vec<Option<[f64; 2]>> {
        let found = season_segments(prints);
        found.into_iter().map(|s| s.map(|s| s.span)).collect()
    }

    fn assert_span(found: Option<[f64; 2]>, start: f64, end: f64) {
        let [s, e] = found.expect("a segment");
        assert!(
            (s - start).abs() < 0.3 && (e - end).abs() < 0.3,
            "{s} {e}, not {start} {end}"
        );
    }

    #[test]
    fn a_segment_needs_three_episodes() {
        let song = noise(1, secs(30.0));
        let a = [song.clone(), noise(2, secs(100.0))].concat();
        let b = [noise(3, secs(20.0)), song, noise(4, secs(100.0))].concat();
        let c = noise(5, secs(130.0));
        assert_eq!(season_spans(&[Some(a), Some(b), Some(c)]), [None; 3]);
    }

    #[test]
    fn duplicates_keep_the_segment_the_season_shares() {
        let theme = noise(1, secs(20.0));
        let a = [noise(2, secs(30.0)), theme.clone(), noise(3, secs(100.0))].concat();
        let c = [noise(4, secs(10.0)), theme.clone(), noise(5, secs(100.0))].concat();
        let d = [theme, noise(6, secs(100.0))].concat();
        let found = season_spans(&[Some(a.clone()), Some(a), Some(c), Some(d)]);
        assert_span(found[0], 30.0, 50.0);
        assert_span(found[1], 30.0, 50.0);
        assert_span(found[2], 10.0, 30.0);
        assert_span(found[3], 0.0, 20.0);
    }

    #[test]
    fn a_segment_names_the_episodes_sharing_it_but_not_a_duplicate() {
        let theme = noise(1, secs(20.0));
        let a = [noise(2, secs(30.0)), theme.clone(), noise(3, secs(100.0))].concat();
        let c = [noise(4, secs(10.0)), theme.clone(), noise(5, secs(100.0))].concat();
        let d = [theme, noise(6, secs(100.0))].concat();
        let found = season_segments(&[Some(a.clone()), Some(a), Some(c), Some(d)]);
        let mut with = found[0].clone().expect("a segment").with;
        with.sort_by_key(|(with, _)| *with);
        let [(2, over_c), (3, over_d)] = with[..] else {
            panic!("{with:?}")
        };
        assert!((over_c - 20.0).abs() < 0.3, "{over_c}");
        assert!((over_d - 30.0).abs() < 0.3, "{over_d}");
    }

    #[test]
    fn two_episodes_need_a_dense_match_that_is_not_the_whole_window() {
        let theme = noise(1, secs(40.0));
        let a = [noise(2, secs(30.0)), theme.clone(), noise(3, secs(100.0))].concat();
        let b = [theme.clone(), noise(4, secs(100.0))].concat();
        let found = season_spans(&[Some(a.clone()), Some(b)]);
        assert_span(found[0], 30.0, 70.0);
        assert_span(found[1], 0.0, 40.0);

        let mut sparse = theme;
        for (i, v) in sparse.iter_mut().enumerate() {
            if i % 5 >= 3 {
                *v = !*v;
            }
        }
        let c = [sparse, noise(4, secs(100.0))].concat();
        assert_eq!(season_spans(&[Some(a.clone()), Some(c)]), [None; 2]);
        assert_eq!(season_spans(&[Some(a.clone()), Some(a)]), [None; 2]);
    }
}
