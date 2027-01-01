use std::path::Path;

use iqleb_core::{
    convert_with, convert_with_resources, ConversionCancellation, ConvertOptions, ConvertReport,
    IqlebError, OnExisting, Progress, ResourceArbiter,
};

fn own_resources() -> ResourceArbiter {
    let cpu = std::thread::available_parallelism().map_or(1, usize::from);
    ResourceArbiter::new(cpu, 2048 * 1024 * 1024)
}

pub fn convert(
    input: &Path,
    output: &Path,
    options: &ConvertOptions,
    progress: impl FnMut(Progress),
) -> Result<ConvertReport, IqlebError> {
    convert_with_resources(input, output, options, &own_resources(), progress)
}

pub fn convert_with_cancellation(
    input: &Path,
    output: &Path,
    options: &ConvertOptions,
    cancellation: &ConversionCancellation,
    progress: impl FnMut(Progress),
) -> Result<ConvertReport, IqlebError> {
    convert_with(
        input,
        output,
        options,
        OnExisting::Replace,
        &own_resources(),
        cancellation,
        progress,
    )
}
