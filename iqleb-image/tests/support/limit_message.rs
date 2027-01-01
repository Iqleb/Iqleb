use iqleb_image::{ImageError, ImageMemoryDetail};

pub fn limit_message(error: ImageError) -> (String, String) {
    match error {
        ImageError::NeedsMemory {
            detail:
                ImageMemoryDetail::DecoderLimits {
                    max_alloc, message, ..
                },
            ..
        } => (max_alloc, message),
        other => panic!("not a decoder limit: {other:?}"),
    }
}
