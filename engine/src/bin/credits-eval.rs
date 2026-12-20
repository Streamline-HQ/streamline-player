//! Measures the credits job against hand-labelled files, and fits its weights.
//!
//! The manifest is YAML: a list of `{ path, credits: [[start, end], ...], candidates: [...] }`,
//! where `credits` holds every stretch of credits of the file (none for a file without), as a
//! person timed them. A chapter named after the credits is left out of it: it would hide what the
//! detector does without one. `--fit` reports each file with weights fitted on all the others, then prints
//! the ones fitted on every file.

use std::path::PathBuf;
use std::time::Instant;

use anyhow::{Context, Result};
use clap::Parser;
use serde::{Deserialize, Serialize};

use engine::analysis::analyze_shared;
use engine::jobs::credits::{self, Candidate, FEATURES, Found, Tail, WEIGHTS};
use engine::jobs::lower_priority;

/// A credits start announced earlier than this cuts the end of the film.
const EARLY_SECS: f64 = 5.0;

#[derive(Parser)]
struct Args {
    manifest: PathBuf,
    /// Fit the weights, and report each file with the ones the other files give.
    #[arg(long)]
    fit: bool,
    /// Keep what was read of every file here, and reuse it when it exists: labels, weights and
    /// segmentation can then be tried without reading the files again.
    #[arg(long)]
    tails: Option<PathBuf>,
    /// Directory holding ffmpeg and ffprobe; PATH when unset.
    #[arg(long)]
    ffmpeg_dir: Option<PathBuf>,
}

#[derive(Deserialize)]
struct Labelled {
    path: PathBuf,
    #[serde(default)]
    credits: Vec<[f64; 2]>,
    #[serde(default)]
    candidates: Vec<Candidate>,
}

struct Read {
    file: Labelled,
    tail: Tail,
    secs: f64,
}

#[derive(Serialize, Deserialize)]
struct Kept {
    path: PathBuf,
    tail: Tail,
    secs: f64,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .init();
    let args = Args::parse();
    let manifest: Vec<Labelled> = serde_yaml_ng::from_str(
        &std::fs::read_to_string(&args.manifest).context("reading the manifest")?,
    )?;
    let mut cfg = engine::config::Config::default();
    if let Some(dir) = args.ffmpeg_dir {
        cfg.ffmpeg_dir = dir;
    }

    let mut kept: Vec<Kept> = match &args.tails {
        Some(p) if p.exists() => serde_json::from_slice(&std::fs::read(p)?)?,
        _ => Vec::new(),
    };
    let mut read = Vec::with_capacity(manifest.len());
    for file in manifest {
        if let Some(i) = kept.iter().position(|k| k.path == file.path) {
            let Kept { tail, secs, .. } = kept.swap_remove(i);
            read.push(Read { file, tail, secs });
            continue;
        }
        let started = Instant::now();
        let analysis = analyze_shared(&cfg.ffprobe(), &file.path, None, &lower_priority)
            .await
            .with_context(|| format!("analysing {}", file.path.display()))?;
        let path = file.path.to_string_lossy().into_owned();
        let tail = credits::read_tail(&cfg, &path, &analysis, &file.candidates, &|_| {}).await?;
        let secs = started.elapsed().as_secs_f64();
        eprintln!("read {} in {secs:.0} s", file.path.display());
        read.push(Read { file, tail, secs });
    }
    if let Some(p) = &args.tails {
        let kept: Vec<Kept> = read
            .iter()
            .map(|r| Kept {
                path: r.file.path.clone(),
                tail: r.tail.clone(),
                secs: r.secs,
            })
            .collect();
        std::fs::write(p, serde_json::to_vec(&kept)?)?;
    }

    let found_with =
        |r: &Read, weights: &_| credits::segments(&r.tail, weights, &r.file.candidates);
    if args.fit {
        let left_out: Vec<_> = (0..read.len())
            .map(|i| {
                let others: Vec<&Read> = read[..i].iter().chain(&read[i + 1..]).collect();
                found_with(&read[i], &fit(&others))
            })
            .collect();
        report(
            "each file with weights fitted on the others",
            &read,
            &left_out,
        );
        let weights = fit(&read.iter().collect::<Vec<_>>());
        println!("\nfitted on all {} files: {weights:?}", read.len());
    } else {
        let found: Vec<_> = read.iter().map(|r| found_with(r, &WEIGHTS)).collect();
        report("all files, current weights", &read, &found);
    }
    Ok(())
}

fn report(title: &str, files: &[Read], found: &[Vec<Found>]) {
    println!("\n{title}");
    println!(
        "{:<48} {:>9} {:>9} {:>8} {:>6}",
        "file", "labelled", "found", "error", "secs"
    );
    let (mut errors, mut early, mut missed, mut extra, mut labelled) = (Vec::new(), 0, 0, 0, 0);
    let (mut lost_all, mut lost_worst) = (0.0, 0.0f64);
    for (r, found) in files.iter().zip(found) {
        let name = r
            .file
            .path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        for label in &r.file.credits {
            labelled += 1;
            match matching(found, label) {
                Some(f) => {
                    let error = f.span[0] - label[0];
                    early += usize::from(error < -EARLY_SECS);
                    errors.push(error.abs());
                    println!(
                        "{:<48} {:>9} {:>9} {:>+8.1} {:>6.0}",
                        truncate(&name, 48),
                        clock(label[0]),
                        clock(f.span[0]),
                        error,
                        r.secs
                    );
                }
                None => {
                    missed += 1;
                    println!(
                        "{:<48} {:>9} {:>9} {:>8} {:>6.0}",
                        truncate(&name, 48),
                        clock(label[0]),
                        "-",
                        "missed",
                        r.secs
                    );
                }
            }
        }
        for f in found {
            if !r.file.credits.iter().any(|l| overlaps(&f.span, l)) {
                extra += 1;
                println!(
                    "{:<48} {:>9} {:>9} {:>8} {:>6.0}",
                    truncate(&name, 48),
                    "-",
                    clock(f.span[0]),
                    "extra",
                    r.secs
                );
            }
        }
        let lost: f64 = found
            .iter()
            .map(|f| {
                f.span[1]
                    - f.span[0]
                    - r.file
                        .credits
                        .iter()
                        .map(|l| shared(&f.span, l))
                        .sum::<f64>()
            })
            .sum();
        lost_all += lost;
        lost_worst = lost_worst.max(lost);
        let all: f64 = r.file.credits.iter().map(|l| l[1] - l[0]).sum();
        let covered: f64 = (found.iter())
            .flat_map(|f| r.file.credits.iter().map(|l| shared(&f.span, l)))
            .sum();
        println!(
            "{:<48} film skipped {:.1} s, credits skipped {:.0} %",
            "",
            lost.abs(),
            100.0 * covered.abs() / all.max(1.0)
        );
    }
    errors.sort_by(f64::total_cmp);
    let pick = |q: f64| {
        errors
            .get(((errors.len() as f64 - 1.0) * q).round() as usize)
            .copied()
            .unwrap_or(f64::NAN)
    };
    let cpu: f64 = files.iter().map(|r| r.secs).sum::<f64>() / files.len().max(1) as f64;
    println!(
        "credits labelled {labelled}, found {}, missed {missed}, extra {extra}; \
         early over {EARLY_SECS} s: {early}; error median {:.1} s, p90 {:.1} s; \
         film skipped {lost_all:.0} s, worst {lost_worst:.1} s; {cpu:.0} s per file",
        errors.len(),
        pick(0.5),
        pick(0.9),
    );
}

fn matching<'a>(found: &'a [Found], label: &[f64; 2]) -> Option<&'a Found> {
    found.iter().find(|f| overlaps(&f.span, label))
}

fn overlaps(a: &[f64; 2], b: &[f64; 2]) -> bool {
    shared(a, b) > 0.0
}

fn shared(a: &[f64; 2], b: &[f64; 2]) -> f64 {
    (a[1].min(b[1]) - a[0].max(b[0])).max(0.0)
}

/// Logistic regression of "inside labelled credits" on every second of the tails. Each file counts
/// for one, half for its credits and half for its film: a long film would otherwise outvote an
/// episode, and film outvote credits.
fn fit(files: &[&Read]) -> [f32; FEATURES + 1] {
    const STEPS: usize = 2000;
    const RATE: f32 = 1.0;
    const L2: f32 = 1e-2;
    let mut rows: Vec<([f32; FEATURES], f32, f32)> = Vec::new();
    for r in files {
        let labels: Vec<bool> = (0..r.tail.seconds.len())
            .map(|i| r.tail.start + i as f64)
            .map(|at| r.file.credits.iter().any(|l| l[0] <= at && at < l[1]))
            .collect();
        let credits = labels.iter().filter(|l| **l).count();
        let film = labels.len() - credits;
        for (s, label) in r.tail.seconds.iter().zip(labels) {
            let of = if label { credits } else { film };
            let share = 0.5 / (of * files.len()) as f32;
            rows.push((s.features(), f32::from(label), share));
        }
    }

    let n = rows.len().max(1) as f32;
    let mean: [f32; FEATURES] =
        std::array::from_fn(|f| rows.iter().map(|r| r.0[f]).sum::<f32>() / n);
    let spread: [f32; FEATURES] = std::array::from_fn(|f| {
        let var = rows.iter().map(|r| (r.0[f] - mean[f]).powi(2)).sum::<f32>() / n;
        var.sqrt()
    });
    for (x, ..) in &mut rows {
        for f in 0..FEATURES {
            x[f] = (x[f] - mean[f]) / spread[f].max(1e-6);
        }
    }

    let mut w = [0f32; FEATURES + 1];
    for _ in 0..STEPS {
        let mut grad = [0f32; FEATURES + 1];
        for (x, y, share) in &rows {
            let z = x.iter().zip(&w).map(|(a, b)| a * b).sum::<f32>() + w[FEATURES];
            let err = share * (1.0 / (1.0 + (-z).exp()) - y);
            for (g, v) in grad.iter_mut().zip(x.iter().chain([&1.0])) {
                *g += err * v;
            }
        }
        for (f, (wi, g)) in w.iter_mut().zip(grad).enumerate() {
            let shrink = if f < FEATURES { L2 * *wi } else { 0.0 };
            *wi -= RATE * (g + shrink);
        }
    }
    for f in 0..FEATURES {
        w[f] /= spread[f].max(1e-6);
        w[FEATURES] -= w[f] * mean[f];
        // A signal no file has (hints) cannot be fitted: it keeps the weight set by hand.
        if spread[f] == 0.0 {
            w[f] = WEIGHTS[f];
        }
    }
    w
}

fn clock(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

fn truncate(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}
