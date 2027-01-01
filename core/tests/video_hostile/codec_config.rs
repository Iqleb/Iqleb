use iqleb_core::video::Container;

use super::support::*;

const HEADER_ELEMENT_LIMIT: usize = 64 << 20;

fn with_private(private: &[u8]) -> Mkv {
    let mut mkv = Mkv::with_blocks(&frames(4, 50));
    mkv.track_extra = el(0x63A2, private);
    mkv
}

fn private_of_size_filling_the_tracks_element(total: usize) -> Vec<u8> {
    let mut pad = total - with_private(&[]).track_entry(1).len();
    loop {
        let private = vec![0xA5; pad];
        let size = with_private(&private).track_entry(1).len();
        if size == total {
            return private;
        }
        pad = (pad + total).saturating_sub(size);
    }
}

#[test]
fn a_codec_configuration_filling_the_header_element_is_copied_byte_for_byte() {
    let private = private_of_size_filling_the_tracks_element(HEADER_ELEMENT_LIMIT);
    let bytes = with_private(&private).build();
    let outcome = convert_bytes(&bytes, "mkv", Container::Mkv);
    outcome.result.as_ref().expect("the configuration converts");
    let (info, _) = read_all(&outcome.output, &Default::default()).unwrap();
    assert!(info.streams[0].config.codec_private == private);
}

#[test]
fn a_codec_configuration_one_byte_over_the_header_element_is_refused() {
    let mut private = private_of_size_filling_the_tracks_element(HEADER_ELEMENT_LIMIT);
    private.push(0xA5);
    let bytes = with_private(&private).build();
    let outcome = convert_bytes(&bytes, "mkv", Container::Mkv);
    assert_refused_with(&outcome, "read-failed", "configuration over the limit");
}
