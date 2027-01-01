use std::path::Path;

use iqleb_image::EncodeFormat;

use crate::audio::{self, CodecError, PcmDecoder};
use crate::convert::resources::memory_share;
use crate::format::{AddonValidator, InputFormat};

const FRAMES_AT_A_TIME: usize = 4096;
pub(super) const STOPPED: &str = "checking it took too long";

pub(crate) fn check(
    file: &Path,
    validator: AddonValidator,
    stop: &dyn Fn() -> bool,
) -> Result<(), String> {
    let AddonValidator::Reader(format) = validator else {
        return super::m4a::check(file, stop);
    };
    super::layout::is_one_whole_file(file, format)?;
    let picture = match format {
        InputFormat::Png => EncodeFormat::Png,
        InputFormat::Jpeg => EncodeFormat::Jpeg,
        InputFormat::Bmp => EncodeFormat::Bmp,
        InputFormat::Tiff => EncodeFormat::Tiff,
        InputFormat::Webp => EncodeFormat::Webp,
        _ => return pcm(file, format, stop),
    };
    image(file, picture, stop)
}

fn image(file: &Path, format: EncodeFormat, stop: &dyn Fn() -> bool) -> Result<(), String> {
    crate::image::bind_decode_budget();
    let frames = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _recovered = crate::panic_scope::enter();
        iqleb_image::check_encoded(format, file, stop)
    }))
    .map_err(|_| "it is damaged".to_string())?
    .map_err(|error| error.to_string())?;
    if frames != 1 {
        return Err(format!("it holds {frames} pictures instead of one"));
    }
    Ok(())
}

fn pcm(file: &Path, format: InputFormat, stop: &dyn Fn() -> bool) -> Result<(), String> {
    let mut decoder = audio::open_decoder(format, file).map_err(text)?;
    let limits = audio::AudioLimits::default();
    let info = decoder.info().clone();
    limits
        .check_declared(file, &info, decoder.tags())
        .map_err(|refusal| refusal.to_string())?;
    let budget = memory_share();
    let mut frames = 0;
    while let Some(chunk) = decoder.next_chunk(FRAMES_AT_A_TIME).map_err(text)? {
        frames += chunk.frames() as u64;
        limits
            .check_extent(&file.display().to_string(), &info.spec, frames)
            .map_err(|refusal| refusal.to_string())?;
        if stop() {
            return Err(STOPPED.to_string());
        }
        if decoder.working_set_bytes() > budget {
            return Err("checking it needs more memory than there is".to_string());
        }
    }
    if frames == 0 {
        return Err("it holds no sound".to_string());
    }
    if info.total_frames.is_some_and(|declared| declared != frames) {
        return Err("it does not hold as much sound as it declares".to_string());
    }
    if format == InputFormat::Flac && info.total_frames.is_none() {
        return Err("it does not say how much sound it holds".to_string());
    }
    if decoder.has_trailing_data() {
        return Err("it holds more data after its end".to_string());
    }
    if decoder.damaged_frames() > 0 || decoder.end_missing() {
        return Err("it is damaged or incomplete".to_string());
    }
    Ok(())
}

fn text(error: CodecError) -> String {
    match error {
        CodecError::Io(error) => error.to_string(),
        CodecError::Refused(refusal) => refusal.to_string(),
        CodecError::Damaged(message) | CodecError::Unsupported(message) => message,
    }
}
