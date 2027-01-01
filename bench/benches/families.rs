#[path = "common/group.rs"]
mod group;

use std::hint::black_box;
use std::path::PathBuf;
use std::time::Duration;

use criterion::{criterion_group, criterion_main, Criterion, Throughput};
use iqleb_bench::*;
use iqleb_core::{allowed_outputs, convert, ConvertOptions, InputFormat, OutputFormat};

fn bench_conversions(
    c: &mut Criterion,
    name: &str,
    inputs: &[(&str, PathBuf)],
    targets: &[OutputFormat],
) {
    let mut group = group::configured(c, name);
    group.measurement_time(Duration::from_secs(3));
    for (from, input) in inputs {
        group.throughput(Throughput::Bytes(file_size(input)));
        let format = match InputFormat::from_path(input).expect("known input format") {
            InputFormat::Txt => InputFormat::PlainText,
            other => other,
        };
        let offered = allowed_outputs(format);
        for &to in targets {
            if *from == to.extension() || !offered.contains(&to) {
                continue;
            }
            let out = scratch_dir().join(format!("{name}-out.{}", to.extension()));
            let options = ConvertOptions {
                to,
                ..Default::default()
            };
            group.bench_function(format!("{from}_to_{}", to.extension()), |b| {
                b.iter(|| {
                    black_box(
                        convert(input, &out, &options, |_| {})
                            .expect("benchmark conversion succeeds"),
                    )
                })
            });
        }
    }
    group.finish();
}

fn families(c: &mut Criterion) {
    bench_conversions(c, "images", &image_fixtures(), &image_targets());
    bench_conversions(c, "audio", &audio_fixtures(), &audio_targets());
    bench_conversions(c, "captions", &caption_fixtures(), &caption_targets());
    bench_conversions(c, "archives", &archive_fixtures(), &archive_targets());
    bench_conversions(c, "models", &model_fixtures(), &model_targets());
    bench_conversions(
        c,
        "fonts_truetype",
        &truetype_fixtures(),
        &truetype_targets(),
    );
    bench_conversions(c, "fonts_cff", &cff_fixtures(), &cff_targets());
    bench_conversions(c, "documents", &document_fixtures(), &document_targets());
}

criterion_group!(benches, families);
criterion_main!(benches);
