//! The pictures at both ends of an intro. A title sequence's music often starts under the scene
//! before it and goes on under the next one, so the sound alone finds too long an intro: the first
//! and the last pictures the episodes share say where the sequence shows.

use std::ops::Range;
use std::path::Path;

use tokio::process::Command;

use super::{JobError, output};

const PICTURE_W: usize = 32;
const PICTURE_H: usize = 18;
const PICTURE_BYTES: usize = PICTURE_W * PICTURE_H;
const FPS: f64 = 2.0;
/// The music led the pictures by 11 s at most in the 62 title sequences measured. Pictures first
/// alike much later follow an opening that differs, and the sound is closer.
const MAX_LEAD_SECS: f64 = 12.0;
/// How far before the sound's end the last shared pictures are looked for: names on black, which
/// differ in each episode, can follow them for ten seconds.
const LOOK_BACK_SECS: f64 = 24.0;
/// How much too late the sound can end: 6 s at most in the 127 title sequences measured.
const MAX_LAG_SECS: f64 = 12.0;
/// The sound places both ends a few seconds apart from one episode to the next.
const MARGIN_SECS: f64 = 6.0;
/// Correlation from which two pictures are one, names written over it or not.
const ALIKE: f32 = 0.85;
/// Under this spread of its pixels, a picture is black or a plain colour, alike in any episode. A
/// logo coming out of the dark or a line drawing on white is barely over it.
const MIN_CONTRAST: f32 = 3.0;
/// A picture is names on black when this share of it is darker than this.
const DARK_SHARE: f32 = 0.9;
const DARK_LUMA: u8 = 30;
/// Shared pictures are a sequence when so many out of a window's hold.
const STEADY_WINDOW: usize = 4;
const STEADY: usize = 3;

/// Two pictures a second of one episode, from `start` on: each one's pixels around their mean and
/// over their spread, or nothing for a plain picture.
pub struct Pictures {
    start: f64,
    shown: Vec<Option<[f32; PICTURE_BYTES]>>,
    /// Which ones are black but for a few names.
    dark: Vec<bool>,
}

impl Pictures {
    /// The pictures that can tell where an intro starts, given where its sound does.
    pub async fn around_start(ffmpeg: &Path, input: &Path, at: f64) -> Result<Self, JobError> {
        let window = STEADY_WINDOW as f64 / FPS;
        let until = at + MAX_LEAD_SECS + MARGIN_SECS + window;
        Self::read(ffmpeg, input, at - MARGIN_SECS, until).await
    }

    /// The pictures that can tell where an intro ends, given where its sound does.
    pub async fn around_end(ffmpeg: &Path, input: &Path, at: f64) -> Result<Self, JobError> {
        Self::read(ffmpeg, input, at - LOOK_BACK_SECS, at + MARGIN_SECS).await
    }

    async fn read(ffmpeg: &Path, input: &Path, from: f64, until: f64) -> Result<Self, JobError> {
        let start = from.max(0.0);
        let length = until - start;
        let mut cmd = Command::new(ffmpeg);
        cmd.args(["-nostdin", "-hide_banner", "-loglevel", "error", "-ss"])
            .arg(start.to_string())
            .arg("-t")
            .arg(length.to_string())
            .arg("-i")
            .arg(input)
            .args(["-map", "0:v:0", "-an", "-sn", "-vf"])
            .arg(format!(
                "fps={FPS},scale={PICTURE_W}:{PICTURE_H}:flags=area,format=gray"
            ))
            .args(["-f", "rawvideo", "-"]);
        Ok(Self::new(start, &output(cmd).await?))
    }

    fn new(start: f64, gray: &[u8]) -> Self {
        let pictures = gray.as_chunks::<PICTURE_BYTES>().0;
        Self {
            start,
            shown: pictures.iter().map(centred).collect(),
            dark: pictures.iter().map(is_dark).collect(),
        }
    }

    fn time(&self, i: usize) -> f64 {
        self.start + i as f64 / FPS
    }

    fn index(&self, at: f64) -> usize {
        ((at - self.start) * FPS).round() as usize
    }

    /// Which of these pictures `other` shows too, given how much later they come here.
    fn alike(&self, among: Range<usize>, other: &Self, later: f64) -> Vec<bool> {
        among
            .map(|i| {
                let picture = self.shown.get(i).and_then(Option::as_ref);
                other.shows(picture, self.time(i) - later)
            })
            .collect()
    }

    /// Whether the picture at `at` is one shown there in `self`, give or take one picture.
    fn shows(&self, picture: Option<&[f32; PICTURE_BYTES]>, at: f64) -> bool {
        let Some(picture) = picture else { return false };
        let near = ((at - self.start) * FPS).round() as isize;
        (near - 1..=near + 1)
            .filter_map(|i| self.shown.get(usize::try_from(i).ok()?)?.as_ref())
            .any(|other| {
                let sum: f32 = picture.iter().zip(other).map(|(a, b)| a * b).sum();
                sum / PICTURE_BYTES as f32 > ALIKE
            })
    }
}

fn centred(gray: &[u8; PICTURE_BYTES]) -> Option<[f32; PICTURE_BYTES]> {
    let mean = gray.iter().map(|&p| f32::from(p)).sum::<f32>() / PICTURE_BYTES as f32;
    let out = gray.map(|p| f32::from(p) - mean);
    let spread = (out.iter().map(|p| p * p).sum::<f32>() / PICTURE_BYTES as f32).sqrt();
    (spread >= MIN_CONTRAST).then(|| out.map(|p| p / spread))
}

fn is_dark(gray: &[u8; PICTURE_BYTES]) -> bool {
    let dark = gray.iter().filter(|&&p| p < DARK_LUMA).count();
    dark as f32 >= DARK_SHARE * PICTURE_BYTES as f32
}

fn is_steady(window: &[bool]) -> bool {
    window.iter().filter(|alike| **alike).count() >= STEADY
}

/// Where the intro starting at `start` in `own` shows: at the first pictures `own` shares with one
/// of the `others`, each given with how much later its pictures come in `own`. The picture only
/// ever moves the start later, and `start` stays when none is shared soon enough.
pub fn shown_from(start: f64, own: &Pictures, others: &[(f64, &Pictures)]) -> f64 {
    let first = own.index(start);
    others
        .iter()
        .filter_map(|(later, other)| {
            own.alike(first..own.shown.len(), other, *later)
                .windows(STEADY_WINDOW)
                .position(|w| w[0] && is_steady(w))
        })
        .min()
        .map(|at| own.time(first + at))
        .filter(|at| *at <= start + MAX_LEAD_SECS)
        .map_or(start, |at| at.max(start))
}

/// Until when the intro ending at `end` in `own` shows: the last pictures `own` shares with one of
/// the `others`, and the names on black after them. The picture only ever moves the end earlier,
/// and `end` stays when none is shared close enough.
pub fn shown_until(end: f64, own: &Pictures, others: &[(f64, &Pictures)]) -> f64 {
    let last = own.index(end).min(own.shown.len());
    others
        .iter()
        .filter_map(|(later, other)| {
            own.alike(0..last, other, *later)
                .windows(STEADY_WINDOW)
                .rposition(|w| w[STEADY_WINDOW - 1] && is_steady(w))
        })
        .max()
        .map(|at| at + STEADY_WINDOW)
        .map(|after| after + own.dark[after..].iter().take_while(|dark| **dark).count())
        .map(|after| own.time(after))
        .filter(|at| *at >= end - MAX_LAG_SECS)
        .map_or(end, |at| at.min(end))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A different picture for every seed, and black for 0.
    fn picture(seed: u32) -> [u8; PICTURE_BYTES] {
        if seed == BLACK {
            return [4; PICTURE_BYTES];
        }
        std::array::from_fn(|i| {
            ((i as u32 / 40 + 1).wrapping_mul(seed.wrapping_mul(2_654_435_761) | 1) >> 24) as u8
        })
    }

    /// Pictures from `start` on, two a second: each seed for so many seconds.
    fn pictures(start: f64, shown: &[(u32, usize)]) -> Pictures {
        let frames: Vec<u8> = (shown.iter())
            .flat_map(|&(seed, secs)| std::iter::repeat_n(picture(seed), secs * 2).flatten())
            .collect();
        Pictures::new(start, &frames)
    }

    const TITLES: [(u32, usize); 4] = [(1, 2), (2, 2), (3, 2), (4, 6)];

    fn after(scene: u32, secs: usize) -> Vec<(u32, usize)> {
        [vec![(scene, secs)], TITLES.to_vec()].concat()
    }

    #[test]
    fn the_start_moves_to_the_first_shared_picture() {
        let a = pictures(94.0, &after(10, 14));
        let b = pictures(44.0, &after(11, 10));
        assert_eq!(shown_from(100.0, &a, &[(54.0, &b)]), 108.0);
    }

    #[test]
    fn titles_drawn_in_pale_lines_are_seen() {
        let pale = |start, scene| {
            let line_art = picture(1).map(|p| 240 + p / 16);
            let frames = [vec![picture(scene); 16], vec![line_art; 40]].concat();
            Pictures::new(start, frames.as_flattened())
        };
        assert_eq!(
            shown_from(100.0, &pale(94.0, 10), &[(50.0, &pale(44.0, 11))]),
            102.0
        );
    }

    #[test]
    fn one_episode_alike_among_others_is_enough() {
        let a = pictures(94.0, &after(10, 14));
        let b = pictures(44.0, &after(11, 10));
        let other_titles = pictures(44.0, &[(12, 30)]);
        let others = [(54.0, &other_titles), (54.0, &b), (54.0, &other_titles)];
        assert_eq!(shown_from(100.0, &a, &others), 108.0);
    }

    #[test]
    fn titles_that_never_look_alike_keep_the_start() {
        let a = pictures(94.0, &[(10, 30)]);
        let b = pictures(44.0, &[(11, 30)]);
        assert_eq!(shown_from(100.0, &a, &[(50.0, &b)]), 100.0);
        assert_eq!(shown_from(100.0, &a, &[]), 100.0);
    }

    #[test]
    fn pictures_shared_too_late_keep_the_start() {
        let a = pictures(94.0, &after(10, 20));
        let b = pictures(44.0, &after(11, 20));
        assert_eq!(shown_from(100.0, &a, &[(50.0, &b)]), 100.0);
    }

    #[test]
    fn pictures_shared_before_the_start_never_move_it_back() {
        let a = pictures(94.0, &after(10, 3));
        let b = pictures(44.0, &after(11, 3));
        assert_eq!(shown_from(100.0, &a, &[(50.0, &b)]), 100.0);
    }

    const BLACK: u32 = 0;

    /// The titles for 14 s, then what comes after them.
    fn until(start: f64, then: &[(u32, usize)]) -> Pictures {
        let titles = [(1, 4), (2, 4), (3, 6)];
        pictures(start, &[&titles, then].concat())
    }

    #[test]
    fn the_end_moves_to_the_last_shared_picture() {
        let a = until(100.0, &[(10, 16)]);
        let b = until(40.0, &[(11, 16)]);
        assert_eq!(shown_until(120.0, &a, &[(60.0, &b)]), 114.0);
        let same_until_108 = pictures(40.0, &[(1, 4), (2, 4), (12, 22)]);
        for others in [[&same_until_108, &b], [&b, &same_until_108]] {
            assert_eq!(shown_until(120.0, &a, &others.map(|o| (60.0, o))), 114.0);
        }
    }

    #[test]
    fn names_on_black_after_the_shared_pictures_are_titles_too() {
        let a = until(100.0, &[(BLACK, 4), (10, 12)]);
        let b = until(40.0, &[(11, 16)]);
        assert_eq!(shown_until(120.0, &a, &[(60.0, &b)]), 118.0);
        assert_eq!(shown_until(116.0, &a, &[(60.0, &b)]), 116.0);
    }

    #[test]
    fn the_end_never_moves_later() {
        let a = until(100.0, &[(10, 16)]);
        let b = until(40.0, &[(11, 16)]);
        assert_eq!(shown_until(112.3, &a, &[(60.0, &b)]), 112.3);
    }

    #[test]
    fn pictures_shared_after_the_end_are_not_titles() {
        let a = until(100.0, &[(10, 8), (4, 8)]);
        let b = until(40.0, &[(11, 8), (4, 8)]);
        assert_eq!(shown_until(120.0, &a, &[(60.0, &b)]), 114.0);
    }

    #[test]
    fn an_end_with_no_shared_picture_near_stays() {
        let a = until(100.0, &[(10, 16)]);
        let b = pictures(40.0, &[(11, 30)]);
        assert_eq!(shown_until(120.0, &a, &[(60.0, &b)]), 120.0);
        assert_eq!(shown_until(120.0, &a, &[]), 120.0);
        let b = until(40.0, &[(11, 16)]);
        assert_eq!(shown_until(126.5, &a, &[(60.0, &b)]), 126.5);
    }

    #[test]
    fn a_lone_alike_picture_in_the_scene_is_not_titles() {
        let a = until(100.0, &[(10, 3), (4, 1), (10, 12)]);
        let b = until(40.0, &[(11, 3), (4, 1), (11, 12)]);
        assert_eq!(shown_until(120.0, &a, &[(60.0, &b)]), 114.0);
    }

    #[test]
    fn black_and_a_lone_alike_picture_are_not_titles() {
        let black = |start| Pictures::new(start, &[4; PICTURE_BYTES * 60]);
        assert_eq!(
            shown_from(100.0, &black(94.0), &[(50.0, &black(44.0))]),
            100.0
        );
        let nearly_black = |start, scene| {
            let faint = picture(20).map(|p| p / 32);
            let frames = [vec![picture(scene); 16], vec![faint; 40]].concat();
            Pictures::new(start, frames.as_flattened())
        };
        assert_eq!(
            shown_from(
                100.0,
                &nearly_black(94.0, 10),
                &[(50.0, &nearly_black(44.0, 11))]
            ),
            100.0
        );
        let a = pictures(94.0, &[(10, 8), (1, 1), (10, 20)]);
        let b = pictures(44.0, &[(11, 8), (1, 1), (11, 20)]);
        assert_eq!(shown_from(100.0, &a, &[(50.0, &b)]), 100.0);
    }
}
