use std::fs::File;
use std::io::{BufReader, Read, SeekFrom};
use std::path::Path;

use iqleb_core::{ConversionCancellation, OnExisting};

use iqleb_core::audio::{
    convert_audio, AudioError, AudioLimits, AudioOptions, AudioReport, AudioRequest, AudioTags,
    ChannelLayout, CodecError, CodecInfo, EncoderCaps, OutputSink, PcmChunk, PcmDecoder,
    PcmEncoder, PcmSpec, Quality, QualitySupport, SampleFormat, SampleRates, StreamInfo,
    TagContainer,
};

const MAGIC: &[u8; 4] = b"IQTC";
const HEADER_BYTES: u64 = 19;
pub const UNKNOWN_FRAMES: u64 = u64::MAX;

pub fn spec(rate: u32, channels: u16, format: SampleFormat) -> PcmSpec {
    PcmSpec {
        sample_rate: rate,
        layout: ChannelLayout::new(channels).unwrap(),
        format,
    }
}

pub fn format_code(format: SampleFormat) -> u8 {
    match format {
        SampleFormat::U8 => 0,
        SampleFormat::S16 => 1,
        SampleFormat::S24 => 2,
        SampleFormat::S32 => 3,
        SampleFormat::F32 => 4,
        SampleFormat::F64 => 5,
    }
}

fn format_of(code: u8) -> SampleFormat {
    [
        SampleFormat::U8,
        SampleFormat::S16,
        SampleFormat::S24,
        SampleFormat::S32,
        SampleFormat::F32,
        SampleFormat::F64,
    ][usize::from(code)]
}

pub fn header(spec: &PcmSpec, declared: u64) -> Vec<u8> {
    let mut bytes = MAGIC.to_vec();
    bytes.extend(spec.sample_rate.to_le_bytes());
    bytes.extend(spec.layout.channels().to_le_bytes());
    bytes.push(format_code(spec.format));
    bytes.extend(declared.to_le_bytes());
    bytes
}

pub fn write_test_file(path: &Path, spec: &PcmSpec, declared: u64, payload: &[u8]) {
    let mut bytes = header(spec, declared);
    bytes.extend(payload);
    std::fs::write(path, bytes).unwrap();
}

pub fn ramp_payload(spec: &PcmSpec, frames: u64) -> Vec<u8> {
    (0..frames * spec.frame_bytes() as u64)
        .map(|index| (index.wrapping_mul(31).wrapping_add(7) % 251) as u8)
        .collect()
}

pub fn write_ramp(path: &Path, spec: &PcmSpec, frames: u64) -> Vec<u8> {
    let payload = ramp_payload(spec, frames);
    write_test_file(path, spec, frames, &payload);
    payload
}

pub fn write_sine(path: &Path, spec: &PcmSpec, frames: u64, hertz: f64, amplitude: f64) {
    assert_eq!(spec.format, SampleFormat::F32);
    let mut payload = Vec::new();
    for frame in 0..frames {
        let value = (amplitude
            * (2.0 * std::f64::consts::PI * hertz * frame as f64 / f64::from(spec.sample_rate))
                .sin()) as f32;
        for _ in 0..spec.channels() {
            payload.extend(value.to_le_bytes());
        }
    }
    write_test_file(path, spec, frames, &payload);
}

pub fn write_constant(path: &Path, spec: &PcmSpec, frames: u64, value: f32) {
    assert_eq!(spec.format, SampleFormat::F32);
    let payload: Vec<u8> = (0..frames * spec.channels() as u64)
        .flat_map(|_| value.to_le_bytes())
        .collect();
    write_test_file(path, spec, frames, &payload);
}

pub fn read_test_file(path: &Path) -> (PcmSpec, u64, Vec<u8>) {
    let bytes = std::fs::read(path).unwrap();
    let (spec, declared) = parse_header(&bytes[..HEADER_BYTES as usize]);
    (spec, declared, bytes[HEADER_BYTES as usize..].to_vec())
}

fn parse_header(bytes: &[u8]) -> (PcmSpec, u64) {
    assert_eq!(&bytes[..4], MAGIC);
    let rate = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
    let channels = u16::from_le_bytes(bytes[8..10].try_into().unwrap());
    let declared = u64::from_le_bytes(bytes[11..19].try_into().unwrap());
    (spec(rate, channels, format_of(bytes[10])), declared)
}

pub const LOSSLESS: CodecInfo = CodecInfo {
    name: "TESTPCM",
    lossy: false,
};
pub const LOSSY: CodecInfo = CodecInfo {
    name: "TESTLOSSY",
    lossy: true,
};
pub const ALL_FORMATS: &[SampleFormat] = &[
    SampleFormat::U8,
    SampleFormat::S16,
    SampleFormat::S24,
    SampleFormat::S32,
    SampleFormat::F32,
    SampleFormat::F64,
];

pub fn open_caps(codec: CodecInfo) -> EncoderCaps {
    EncoderCaps {
        codec,
        sample_rates: SampleRates::ANY,
        max_channels: 8,
        formats: ALL_FORMATS,
        quality: QualitySupport::NONE,
        tags: TagContainer::Id3v2,
    }
}

pub struct TestDecoder {
    info: StreamInfo,
    tags: AudioTags,
    reader: BufReader<File>,
    pub calls: usize,
    pub largest_request: usize,
    pub working_set: usize,
    pub grow_after_calls: Option<(usize, usize)>,
    pub fail_after_calls: Option<usize>,
}

impl TestDecoder {
    pub fn open(path: &Path) -> Self {
        Self::open_as(path, LOSSLESS, AudioTags::default())
    }

    pub fn open_with_tags(path: &Path, tags: AudioTags) -> Self {
        Self::open_as(path, LOSSLESS, tags)
    }

    pub fn open_as(path: &Path, codec: CodecInfo, tags: AudioTags) -> Self {
        let mut reader = BufReader::new(File::open(path).unwrap());
        let mut head = [0_u8; HEADER_BYTES as usize];
        reader.read_exact(&mut head).unwrap();
        let (spec, declared) = parse_header(&head);
        let total_frames = (declared != UNKNOWN_FRAMES).then_some(declared);
        Self {
            info: StreamInfo {
                container: "TESTCONTAINER",
                codec,
                spec,
                total_frames,
                bit_depth: (!codec.lossy).then_some(spec.format.bits()),
                bitrate_bps: None,
            },
            tags,
            reader,
            calls: 0,
            largest_request: 0,
            working_set: 4096,
            grow_after_calls: None,
            fail_after_calls: None,
        }
    }

    pub fn declare(&mut self, frames: Option<u64>) {
        self.info.total_frames = frames;
    }

    pub fn declare_rate(&mut self, rate: u32) {
        self.info.spec.sample_rate = rate;
    }
}

impl PcmDecoder for TestDecoder {
    fn info(&self) -> &StreamInfo {
        &self.info
    }

    fn tags(&self) -> &AudioTags {
        &self.tags
    }

    fn next_chunk(&mut self, max_frames: usize) -> Result<Option<PcmChunk>, CodecError> {
        self.calls += 1;
        if self
            .fail_after_calls
            .is_some_and(|after| self.calls > after)
        {
            return Err(CodecError::Damaged(
                "the test stream is damaged".to_string(),
            ));
        }
        self.largest_request = self.largest_request.max(max_frames);
        if let Some((after, bytes)) = self.grow_after_calls {
            if self.calls > after {
                self.working_set = bytes;
            }
        }
        let frame_bytes = self.info.spec.frame_bytes();
        let mut data = vec![0_u8; max_frames * frame_bytes];
        let mut filled = 0;
        while filled < data.len() {
            let read = self.reader.read(&mut data[filled..])?;
            if read == 0 {
                break;
            }
            filled += read;
        }
        data.truncate(filled - filled % frame_bytes);
        if data.is_empty() {
            return Ok(None);
        }
        Ok(PcmChunk::new(self.info.spec, data))
    }

    fn working_set_bytes(&self) -> usize {
        self.working_set
    }
}

pub struct TestEncoder {
    caps: EncoderCaps,
    spec: Option<PcmSpec>,
    frames: u64,
    pub chunks: usize,
    pub fail_after_chunks: Option<usize>,
    pub working_set: usize,
    pub seen_spec: Option<PcmSpec>,
    pub seen_quality: Option<Quality>,
    pub seen_tags: Option<AudioTags>,
    pub finished: bool,
    pub cancel_in_finish: Option<ConversionCancellation>,
}

impl TestEncoder {
    pub fn new(caps: EncoderCaps) -> Self {
        Self {
            caps,
            spec: None,
            frames: 0,
            chunks: 0,
            fail_after_chunks: None,
            working_set: 8192,
            seen_spec: None,
            seen_quality: None,
            seen_tags: None,
            finished: false,
            cancel_in_finish: None,
        }
    }

    pub fn lossless() -> Self {
        Self::new(open_caps(LOSSLESS))
    }
}

impl PcmEncoder for TestEncoder {
    fn caps(&self) -> &EncoderCaps {
        &self.caps
    }

    fn begin(
        &mut self,
        sink: &mut dyn OutputSink,
        spec: &PcmSpec,
        quality: Option<Quality>,
        tags: &AudioTags,
    ) -> Result<(), CodecError> {
        sink.write_all(&header(spec, 0))?;
        self.spec = Some(*spec);
        self.seen_spec = Some(*spec);
        self.seen_quality = quality;
        self.seen_tags = Some(tags.clone());
        Ok(())
    }

    fn write(&mut self, sink: &mut dyn OutputSink, chunk: &PcmChunk) -> Result<(), CodecError> {
        assert_eq!(Some(chunk.spec()), self.spec);
        if self.fail_after_chunks == Some(self.chunks) {
            return Err(CodecError::Io(std::io::Error::other(
                "test encoder failure",
            )));
        }
        sink.write_all(chunk.bytes())?;
        self.chunks += 1;
        self.frames += chunk.frames() as u64;
        Ok(())
    }

    fn finish(&mut self, sink: &mut dyn OutputSink) -> Result<(), CodecError> {
        sink.seek(SeekFrom::Start(HEADER_BYTES - 8))?;
        sink.write_all(&self.frames.to_le_bytes())?;
        self.finished = true;
        if let Some(cancellation) = &self.cancel_in_finish {
            cancellation.cancel();
        }
        Ok(())
    }

    fn working_set_bytes(&self) -> usize {
        self.working_set
    }
}

pub fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

pub fn convert_with(
    input: &Path,
    output: &Path,
    decoder: &mut TestDecoder,
    encoder: &mut TestEncoder,
    options: &AudioOptions,
    limits: &AudioLimits,
) -> Result<AudioReport, AudioError> {
    let cancellation = ConversionCancellation::new();
    convert_audio(
        &AudioRequest {
            input,
            output,
            options,
            limits,
            on_existing: OnExisting::Replace,
            cancellation: &cancellation,
        },
        decoder,
        encoder,
        |_| {},
    )
}

pub fn convert_plain(
    input: &Path,
    output: &Path,
    encoder: &mut TestEncoder,
) -> Result<AudioReport, AudioError> {
    let mut decoder = TestDecoder::open(input);
    convert_with(
        input,
        output,
        &mut decoder,
        encoder,
        &AudioOptions::default(),
        &AudioLimits::default(),
    )
}

pub enum Tamper {
    WrongChannels,
    TooManyFrames,
    SmallChunks(usize),
}

pub struct TamperedDecoder {
    inner: TestDecoder,
    tamper: Option<Tamper>,
    cancel_on_first_call: Option<ConversionCancellation>,
    cancel_on_advance: Option<(usize, ConversionCancellation)>,
    pub advances: usize,
}

impl TamperedDecoder {
    pub fn new(inner: TestDecoder) -> Self {
        Self {
            inner,
            tamper: None,
            cancel_on_first_call: None,
            cancel_on_advance: None,
            advances: 0,
        }
    }

    pub fn tamper(mut self, tamper: Tamper) -> Self {
        self.tamper = Some(tamper);
        self
    }

    pub fn cancel_on_first_call(mut self, cancellation: &ConversionCancellation) -> Self {
        self.cancel_on_first_call = Some(cancellation.clone());
        self
    }

    pub fn cancel_on_advance(mut self, at: usize, cancellation: &ConversionCancellation) -> Self {
        self.cancel_on_advance = Some((at, cancellation.clone()));
        self
    }

    pub fn chunk_calls(&self) -> usize {
        self.inner.calls
    }
}

impl PcmDecoder for TamperedDecoder {
    fn info(&self) -> &StreamInfo {
        self.inner.info()
    }

    fn tags(&self) -> &AudioTags {
        self.inner.tags()
    }

    fn next_chunk(&mut self, max_frames: usize) -> Result<Option<PcmChunk>, CodecError> {
        if let Some(cancellation) = &self.cancel_on_first_call {
            cancellation.cancel();
        }
        let asked = match self.tamper {
            Some(Tamper::TooManyFrames) => max_frames + 1,
            Some(Tamper::SmallChunks(frames)) => max_frames.min(frames),
            _ => max_frames,
        };
        let chunk = self.inner.next_chunk(asked)?;
        Ok(match (chunk, &self.tamper) {
            (Some(chunk), Some(Tamper::WrongChannels)) => {
                let other = spec(chunk.spec().sample_rate, 1, chunk.spec().format);
                PcmChunk::new(other, chunk.bytes().to_vec())
            }
            (chunk, _) => chunk,
        })
    }

    fn advance(&mut self) -> Result<bool, CodecError> {
        self.advances += 1;
        let Some((at, cancellation)) = &self.cancel_on_advance else {
            return Ok(false);
        };
        if self.advances == *at {
            cancellation.cancel();
        }
        Ok(self.advances < at + 5)
    }

    fn working_set_bytes(&self) -> usize {
        self.inner.working_set_bytes()
    }
}
