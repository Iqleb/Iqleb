use super::*;

fn wide_bmp(dir: &Path, name: &str, side: i32) -> std::path::PathBuf {
    let input = dir.join(name);
    let pixel = iqleb_image::DecodedImage::from_rgba8(1, 1, vec![0; 4]).unwrap();
    let mut bmp = iqleb_image::encode_to_memory(
        iqleb_image::EncodeFormat::Bmp,
        &pixel,
        iqleb_image::ImageOptions::default(),
    )
    .unwrap();
    bmp[18..22].copy_from_slice(&side.to_le_bytes());
    bmp[22..26].copy_from_slice(&side.to_le_bytes());
    std::fs::write(&input, bmp).unwrap();
    input
}

fn charge_outside_a_map(input: &Path, to: OutputFormat, budget: usize) -> usize {
    let resources = ResourceArbiter::new(1, budget);
    let _permit = acquire(&resources, input, to).unwrap();
    resources.usage().memory_bytes
}

fn charge(input: &Path, to: OutputFormat, budget: usize) -> usize {
    in_a_map(|| charge_outside_a_map(input, to, budget))
}

#[test]
fn a_conversion_outside_a_map_is_charged_its_encode_peak() {
    let dir = tempfile::tempdir().unwrap();
    let input = wide_bmp(dir.path(), "wide.bmp", 2048);
    let charge = charge_outside_a_map(&input, OutputFormat::Png, 2048 * MIB);
    assert_eq!(charge, 2048 * 2048 * 58);
}

#[test]
fn webp_output_is_charged_its_encode_peak_and_other_targets_the_decode_estimate() {
    let dir = tempfile::tempdir().unwrap();
    let input = wide_bmp(dir.path(), "wide.bmp", 8192);
    let pixels = 8192 * 8192 * 4;
    assert_eq!(charge(&input, OutputFormat::Jpeg, 2048 * MIB), pixels);
    assert_eq!(charge(&input, OutputFormat::Webp, 2048 * MIB), pixels * 6);
}

#[test]
fn png_output_is_charged_its_encode_peak_up_to_the_budget() {
    let dir = tempfile::tempdir().unwrap();
    let input = wide_bmp(dir.path(), "wide.bmp", 8192);
    let pixels = 8192 * 8192;
    assert_eq!(charge(&input, OutputFormat::Png, 4096 * MIB), pixels * 58);
    assert_eq!(charge(&input, OutputFormat::Png, 192 * MIB), 192 * MIB);
}

#[test]
fn bmp_and_tiff_output_are_charged_their_encode_peak() {
    let dir = tempfile::tempdir().unwrap();
    let input = wide_bmp(dir.path(), "wide.bmp", 8192);
    let pixels = 8192 * 8192;
    assert_eq!(charge(&input, OutputFormat::Bmp, 4096 * MIB), pixels * 20);
    assert_eq!(charge(&input, OutputFormat::Tiff, 4096 * MIB), pixels * 16);
}

#[test]
fn oversized_image_jobs_are_clamped_to_the_budget() {
    let dir = tempfile::tempdir().unwrap();
    let input = wide_bmp(dir.path(), "wide.bmp", 8192);
    for to in [OutputFormat::Webp, OutputFormat::Jpeg] {
        assert_eq!(charge(&input, to, 192 * MIB), 192 * MIB, "{to:?}");
    }
}

fn in_a_map<R: Send>(work: impl Fn() -> R + Sync) -> R {
    let resources = ResourceArbiter::new(1, 2048 * MIB);
    resources.map(&[()], 1, |_| work()).remove(0)
}

fn a_second_webp_job_waits(budget: usize, patience: Duration) -> bool {
    let dir = tempfile::tempdir().unwrap();
    let input = wide_bmp(dir.path(), "wide.bmp", 8192);
    let resources = ResourceArbiter::new(2, budget);
    let cancellation = ConversionCancellation::new();
    let acquire = || resources.acquire(&input, OutputFormat::Webp, &cancellation);
    in_a_map(|| {
        let first = acquire().unwrap();
        let (sender, receiver) = mpsc::channel();
        std::thread::scope(|scope| {
            let worker = scope.spawn(|| {
                in_a_map(|| drop(acquire().unwrap()));
                sender.send(()).unwrap();
            });
            let waits = receiver.recv_timeout(patience).is_err();
            drop(first);
            worker.join().unwrap();
            waits
        })
    })
}

#[test]
fn webp_jobs_whose_encode_peaks_do_not_fit_together_are_not_admitted_together() {
    let pixels = 8192 * 8192 * 4;
    assert!(a_second_webp_job_waits(
        7 * pixels,
        Duration::from_millis(300)
    ));
}

#[test]
fn webp_jobs_whose_encode_peaks_fit_together_are_admitted_together() {
    let pixels = 8192 * 8192 * 4;
    assert!(!a_second_webp_job_waits(
        12 * pixels,
        Duration::from_secs(10)
    ));
}

#[test]
fn a_supplied_frame_decides_the_image_decode_estimate_not_the_file_header() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("tiny.png");
    let tiny = iqleb_image::DecodedImage::from_rgba8(1, 1, vec![0; 4]).unwrap();
    iqleb_image::encode_to_path(&input, &tiny, iqleb_image::ImageOptions::default()).unwrap();
    let alone = image_decode_bytes(&input, OutputFormat::Png);
    let large = iqleb_image::DecodedImage::from_rgba8(1000, 1000, vec![0; 4_000_000]).unwrap();
    crate::image::supply(&input, large);
    let supplied = image_decode_bytes(&input, OutputFormat::Png);
    assert!(supplied > alone * 1000, "{supplied} against {alone}");
}

fn encode_in_a_job(charge_side: (u32, u32)) -> impl Fn(&usize) -> Result<(), String> {
    crate::image::bind_decode_budget();
    let image = iqleb_image::DecodedImage::from_dynamic(image::DynamicImage::new_luma8(
        charge_side.0,
        charge_side.1,
    ));
    move |_: &usize| {
        iqleb_image::encode(
            iqleb_image::EncodeFormat::Webp,
            &image,
            iqleb_image::ImageOptions::default(),
            &mut std::io::Cursor::new(Vec::new()),
        )
        .map_err(|error| error.to_string())
    }
}

fn l8_charge(side: (u32, u32)) -> usize {
    let charge = iqleb_image::guard::webp_encode_bytes(image::ColorType::L8, side.0, side.1, 1);
    usize::try_from(charge).unwrap()
}

#[test]
fn a_webp_encode_whose_charge_fits_the_whole_budget_is_admitted_in_a_shared_job() {
    let side = (12288, 8192);
    let charge = l8_charge(side);
    let encode = encode_in_a_job(side);
    let shared = ResourceArbiter::new(2, 2 * charge - 2);
    assert!(charge > shared.limits().1 / 2);
    assert_eq!(shared.map(&[0, 1], 2, &encode), [Ok(()), Ok(())]);
}

#[test]
fn a_refused_webp_encode_in_a_shared_job_advises_the_whole_budget_it_needs() {
    let side = (12288, 8192);
    let charge = l8_charge(side);
    let encode = encode_in_a_job(side);
    let short = ResourceArbiter::new(2, charge - 1);
    let advised = charge.div_ceil(MIB);
    for message in short.map(&[0, 1], 2, &encode) {
        let message = message.unwrap_err();
        assert!(
            message.ends_with(&format!(
                "; IQLEB_MEMORY_BUDGET_MB={advised} or more would allow it"
            )),
            "{message}"
        );
    }
}

#[test]
fn the_whole_budget_is_the_process_limit_outside_a_map_and_the_map_budget_inside_it() {
    assert_eq!(memory_budget(), process_resources().limits().1);
    let outer = ResourceArbiter::new(2, 4096 * MIB);
    let seen = outer.map(&[0, 1], 2, |_| {
        let inner = ResourceArbiter::new(1, 1024 * MIB);
        let nested = inner.map(&[0], 1, |_| memory_budget());
        (memory_budget(), nested[0], memory_share())
    });
    assert_eq!(
        seen,
        [
            (4096 * MIB, 1024 * MIB, 2048 * MIB),
            (4096 * MIB, 1024 * MIB, 2048 * MIB)
        ]
    );
    assert_eq!(memory_budget(), process_resources().limits().1);
}

#[test]
fn the_whole_budget_is_at_least_one_byte() {
    let none = ResourceArbiter::new(1, 0);
    assert_eq!(none.map(&[0], 1, |_| memory_budget()), [1]);
    let one = ResourceArbiter::new(1, 1);
    assert_eq!(one.map(&[0], 1, |_| memory_budget()), [1]);
}
