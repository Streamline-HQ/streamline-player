//! The pictures around an intro's start. A title sequence's music often starts under the scene
//! before it, so the sound alone places the start too early: the first pictures the episodes share
//! say where the sequence shows.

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
/// The sound places the start a few seconds apart from one episode to the next.
const MARGIN_SECS: f64 = 6.0;
/// Correlation from which two pictures are one, names written over it or not.
const ALIKE: f32 = 0.85;
/// Under this spread of its pixels, a picture is black or a plain colour, alike in any episode. A
/// logo coming out of the dark or a line drawing on white is barely over it.
const MIN_CONTRAST: f32 = 3.0;
/// Shared pictures are a sequence when so many out of a window's hold.
const STEADY_WINDOW: usize = 4;
const STEADY: usize = 3;

/// Two pictures a second of one episode, from `start` on: each one's pixels around their mean and
/// over their spread, or nothing for a plain picture.
pub struct Pictures {
    start: f64,
    shown: Vec<Option<[f32; PICTURE_BYTES]>>,
}

impl Pictures {
    /// The pictures that can tell where an intro starts, given where its sound does.
    pub async fn around(ffmpeg: &Path, input: &Path, intro: f64) -> Result<Self, JobError> {
        let start = (intro - MARGIN_SECS).max(0.0);
        let length = intro + MAX_LEAD_SECS + MARGIN_SECS + STEADY_WINDOW as f64 / FPS - start;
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
        let shown = gray.as_chunks::<PICTURE_BYTES>().0.iter().map(centred);
        Self {
            start,
            shown: shown.collect(),
        }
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

/// Where the intro starting at `start` in `own` shows: at the first pictures `own` shares with one
/// of the `others`, each given with how much later its pictures come in `own`. The picture only
/// ever moves the start later, and `start` stays when none is shared soon enough.
pub fn shown_from(start: f64, own: &Pictures, others: &[(f64, &Pictures)]) -> f64 {
    let first = ((start - own.start) * FPS).round() as usize;
    let time = |i: usize| own.start + i as f64 / FPS;
    others
        .iter()
        .filter_map(|(later, other)| {
            let alike: Vec<bool> = (own.shown.iter().enumerate().skip(first))
                .map(|(i, picture)| other.shows(picture.as_ref(), time(i) - later))
                .collect();
            alike
                .windows(STEADY_WINDOW)
                .position(|w| w[0] && w.iter().filter(|a| **a).count() >= STEADY)
        })
        .min()
        .map(|at| time(first + at))
        .filter(|at| *at <= start + MAX_LEAD_SECS)
        .map_or(start, |at| at.max(start))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A different picture for every seed.
    fn picture(seed: u32) -> [u8; PICTURE_BYTES] {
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
