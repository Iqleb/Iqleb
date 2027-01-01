#![allow(dead_code)]

fn segment(marker: u8, data: &[u8]) -> Vec<u8> {
    [
        &[0xFF, marker][..],
        &(data.len() as u16 + 2).to_be_bytes(),
        data,
    ]
    .concat()
}

pub fn flat_jpeg(width: u32, height: u32) -> Vec<u8> {
    let mut frame = vec![8];
    frame.extend((height as u16).to_be_bytes());
    frame.extend((width as u16).to_be_bytes());
    frame.push(3);
    for id in 1..=3 {
        frame.extend([id, 0x11, 0]);
    }
    let table = |class: u8| {
        let mut data = vec![class, 1];
        data.extend([0; 15]);
        data.push(0);
        data
    };
    let mut scan = vec![3];
    for id in 1..=3 {
        scan.extend([id, 0x00]);
    }
    scan.extend([0, 63, 0]);
    let blocks = u64::from(width.div_ceil(8)) * u64::from(height.div_ceil(8));
    let mut out = vec![0xFF, 0xD8];
    out.extend(segment(0xDB, &[&[0][..], &[1; 64]].concat()));
    out.extend(segment(0xC0, &frame));
    out.extend(segment(0xC4, &table(0x00)));
    out.extend(segment(0xC4, &table(0x10)));
    out.extend(segment(0xDA, &scan));
    out.resize(out.len() + (blocks * 6).div_ceil(8) as usize, 0);
    out.extend([0xFF, 0xD9]);
    out
}
