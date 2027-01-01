use iqleb_core::audio::{open_decoder, AudioTags, PcmDecoder};
use iqleb_core::InputFormat;

use super::support::{aiff_with, info_chunk, raw_chunk, signal, wav_with, Depth, RATE_44100};

fn id3(frames: &[(&[u8; 4], &str)]) -> Vec<u8> {
    let mut body = Vec::new();
    for (id, value) in frames {
        body.extend(*id);
        body.extend((value.len() as u32 + 1).to_be_bytes());
        body.extend([0, 0, 0]);
        body.extend(value.as_bytes());
    }
    let size = body.len() as u32;
    let mut tag = b"ID3\x03\x00\x00".to_vec();
    tag.extend([21, 14, 7, 0].map(|shift| (size >> shift) as u8 & 0x7F));
    tag.extend(body);
    tag
}

fn tags(name: &str, format: InputFormat, bytes: &[u8]) -> AudioTags {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    std::fs::write(&path, bytes).unwrap();
    open_decoder(format, &path).unwrap().tags().clone()
}

fn wav_tags(extra: &[Vec<u8>]) -> AudioTags {
    let data = signal(Depth::S16, 1, 64);
    tags(
        "in.wav",
        InputFormat::Wav,
        &wav_with(44_100, 1, Depth::S16, extra, &data),
    )
}

#[test]
fn a_wav_carries_the_tags_of_its_id3_chunk_in_either_spelling() {
    for name in [b"id3 ", b"ID3 "] {
        let found = wav_tags(&[raw_chunk(
            name,
            &id3(&[(b"TIT2", "Title"), (b"TPE2", "Band"), (b"TRCK", "3/9")]),
        )]);
        assert_eq!(found.title.as_deref(), Some("Title"));
        assert_eq!(found.album_artist.as_deref(), Some("Band"));
        assert_eq!(found.track.map(|track| track.number), Some(3));
    }
}

#[test]
fn an_info_chunk_keeps_its_value_wherever_it_stands() {
    let own = info_chunk(&[(b"INAM", "Own")]);
    let other = raw_chunk(b"id3 ", &id3(&[(b"TIT2", "Other"), (b"TALB", "Album")]));
    for extra in [[own.clone(), other.clone()], [other, own]] {
        let found = wav_tags(&extra);
        assert_eq!(found.title.as_deref(), Some("Own"));
        assert_eq!(found.album.as_deref(), Some("Album"));
    }
}

#[test]
fn a_damaged_id3_chunk_does_not_stop_the_sound() {
    let mut cut = id3(&[(b"TIT2", "Title")]);
    cut.truncate(14);
    assert_eq!(wav_tags(&[raw_chunk(b"id3 ", &cut)]).title, None);
}

#[test]
fn an_aiff_carries_the_tags_of_its_id3_chunk() {
    let mut chunk = b"ID3 ".to_vec();
    let tag = id3(&[(b"TPE1", "Artist")]);
    chunk.extend((tag.len() as u32).to_be_bytes());
    chunk.extend(&tag);
    chunk.resize(chunk.len() + tag.len() % 2, 0);
    let data = signal(Depth::S16, 1, 64);
    let bytes = aiff_with(RATE_44100, 1, 64, 16, None, &[chunk], &data);
    let found = tags("in.aiff", InputFormat::Aiff, &bytes);
    assert_eq!(found.artist.as_deref(), Some("Artist"));
}
