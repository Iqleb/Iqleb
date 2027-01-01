use super::*;

fn stream(prefix: usize, stride: usize, packets: usize) -> Vec<u8> {
    let mut bytes = vec![0; stride * packets];
    for packet in 0..packets {
        bytes[prefix + packet * stride] = 0x47;
    }
    bytes
}

#[test]
fn five_packets_in_a_row_name_the_layout_within_the_probed_bytes() {
    for (prefix, stride) in [(0, 188), (4, 192), (0, 204)] {
        let head = stream(prefix, stride, 5);
        assert_eq!(transport_stream_layout(&head), Some((prefix, stride)));
        let probed = &head[..head.len().min(TRANSPORT_STREAM_PROBE_BYTES)];
        assert_eq!(transport_stream_layout(probed), Some((prefix, stride)));
        assert_eq!(
            transport_stream_layout(&stream(prefix, stride, 4)),
            None,
            "four packets of {stride}"
        );
    }
    let longest = stream(0, 204, 5);
    assert!(transport_stream_layout(&longest[..TRANSPORT_STREAM_PROBE_BYTES - 1]).is_none());
}

#[test]
fn source_code_is_no_stream() {
    for text in ["", "G", "export const G = 1;\n", "import { G } from 'g';\n"] {
        assert_eq!(transport_stream_layout(text.repeat(100).as_bytes()), None);
    }
}
