use std::path::Path;
use std::process::{Command, Stdio};

use iqleb_core::subtitle::{parse_srt, parse_vtt};

use super::support::{fixture, text};

fn ffmpeg_available() -> bool {
    Command::new("ffmpeg")
        .arg("-version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

fn plain(spans: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for character in spans.chars() {
        match character {
            '<' => inside = true,
            '>' if inside => inside = false,
            _ if !inside => out.push(character),
            _ => {}
        }
    }
    out.split('\n')
        .map(str::trim)
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_owned()
}

fn ffmpeg_cues(path: &Path) -> Result<Vec<(u64, u64, String)>, String> {
    let output = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(path)
        .args(["-f", "webvtt", "-"])
        .stdin(Stdio::null())
        .output()
        .map_err(|error| error.to_string())?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    let captions =
        parse_vtt(&String::from_utf8_lossy(&output.stdout)).map_err(|e| e.to_string())?;
    Ok(captions
        .cues
        .iter()
        .map(|cue| (cue.start, cue.end, plain(&text(&cue.spans))))
        .collect())
}

fn iqleb_cues(source: &str) -> Result<Vec<(u64, u64, String)>, String> {
    let captions = parse_srt(source).map_err(|error| error.to_string())?;
    Ok(captions
        .cues
        .iter()
        .map(|cue| (cue.start, cue.end, plain(&text(&cue.spans))))
        .collect())
}

fn generated(seed: u64) -> String {
    let mut state = seed;
    let mut next = move |bound: u64| {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (state >> 33) % bound
    };
    let words = [
        "alpha",
        "\u{645}\u{631}\u{62D}\u{628}\u{627}",
        "\u{5E9}\u{5DC}\u{5D5}\u{5DD}",
        "\u{4F60}\u{597D}",
        "<i>it</i>",
        "x & y",
        "1 < 2",
    ];
    let mut out = String::new();
    let mut at = 0u64;
    for number in 1..=40 {
        at += next(3000) + 1;
        let end = at + next(4000) + 1;
        let clock = |ms: u64| {
            format!(
                "{:02}:{:02}:{:02},{:03}",
                ms / 3_600_000,
                ms / 60_000 % 60,
                ms / 1000 % 60,
                ms % 1000
            )
        };
        let lines: Vec<String> = (0..=next(2))
            .map(|_| {
                (0..=next(4))
                    .map(|_| words[next(words.len() as u64) as usize])
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect();
        out.push_str(&format!(
            "{number}\n{} --> {}\n{}\n\n",
            clock(at),
            clock(end),
            lines.join("\n")
        ));
        at = end;
    }
    out
}

const EXPLAINED: [&str; 4] = [
    "empty-cue.srt",
    "nul-bytes.srt",
    "overlong-hours.srt",
    "reversed-range.srt",
];

fn compare(label: &str, source: &str, dir: &Path) -> Vec<String> {
    let source = source.trim_start_matches('\u{feff}');
    let path = dir.join("case.srt");
    std::fs::write(&path, source).unwrap();
    let (ours, theirs) = match (iqleb_cues(source), ffmpeg_cues(&path)) {
        (Ok(ours), Ok(theirs)) => (ours, theirs),
        (Err(_), Err(_)) => return Vec::new(),
        (ours, theirs) => {
            return vec![format!(
                "{label}: iqleb {:?}, ffmpeg {:?}",
                ours.map(|c| c.len()),
                theirs.map(|c| c.len())
            )]
        }
    };
    let mut found = Vec::new();
    if ours.len() != theirs.len() {
        found.push(format!(
            "{label}: cue count iqleb {} ffmpeg {}",
            ours.len(),
            theirs.len()
        ));
    }
    for (at, (a, b)) in ours.iter().zip(&theirs).enumerate() {
        if a != b {
            found.push(format!("{label}: cue {at} iqleb {a:?} ffmpeg {b:?}"));
        }
    }
    found
}

#[test]
#[ignore = "development only: needs ffmpeg on the path"]
fn the_srt_reader_agrees_with_ffmpeg_on_cue_count_timings_and_text() {
    if !ffmpeg_available() {
        eprintln!("skipped: ffmpeg is not installed");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let mut differences = Vec::new();
    for name in [
        "basic.srt",
        "cjk.srt",
        "hebrew.srt",
        "arabic.srt",
        "rtl-mixed.srt",
        "bidi-controls.srt",
    ] {
        let source = std::fs::read_to_string(fixture(name)).unwrap();
        differences.extend(compare(name, &source, dir.path()));
    }
    let seeds = Path::new(env!("CARGO_MANIFEST_DIR")).join("fuzz/corpus/srt_read");
    let mut names: Vec<_> = std::fs::read_dir(seeds)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    names.sort();
    for path in names {
        if let Ok(source) = std::fs::read_to_string(&path) {
            let label = path.file_name().unwrap().to_string_lossy().into_owned();
            let found = compare(&label, &source, dir.path());
            if EXPLAINED.contains(&label.as_str()) {
                assert!(!found.is_empty(), "{label} no longer differs");
            } else {
                differences.extend(found);
            }
        }
    }
    for seed in 1..=25 {
        differences.extend(compare(
            &format!("generated {seed}"),
            &generated(seed),
            dir.path(),
        ));
    }
    for difference in &differences {
        eprintln!("{difference}");
    }
    assert!(differences.is_empty(), "{} differences", differences.len());
}
