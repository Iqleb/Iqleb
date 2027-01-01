use liblzma::stream::{Check, Filters, LzmaOptions, MatchFinder, Stream};
use liblzma::write::XzEncoder;
use std::io::Write;

fn options() -> LzmaOptions {
    let mut options = LzmaOptions::new_preset(6).unwrap();
    options.match_finder(MatchFinder::HashChain4);
    options
}

fn finish(stream: Stream, content: &[u8]) -> Vec<u8> {
    let mut encoder = XzEncoder::new_stream(Vec::new(), stream);
    encoder.write_all(content).unwrap();
    encoder.finish().unwrap()
}

pub fn xz(content: &[u8]) -> Vec<u8> {
    let mut filters = Filters::new();
    filters.lzma2(&options());
    finish(
        Stream::new_stream_encoder(&filters, Check::Crc64).unwrap(),
        content,
    )
}

pub fn lzma(content: &[u8]) -> Vec<u8> {
    finish(Stream::new_lzma_encoder(&options()).unwrap(), content)
}
