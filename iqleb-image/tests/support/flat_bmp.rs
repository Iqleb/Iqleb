use std::io::Write;
use std::path::Path;

pub fn write_flat_bmp(path: &Path, width: u32, height: u32, bits: u16) {
    let stride = (u64::from(width) * u64::from(bits)).div_ceil(32) * 4;
    let pixels = stride * u64::from(height);
    let mut head = b"BM".to_vec();
    head.extend(((54 + pixels) as u32).to_le_bytes());
    head.extend([0; 4]);
    head.extend(54u32.to_le_bytes());
    head.extend(40u32.to_le_bytes());
    head.extend(width.to_le_bytes());
    head.extend(height.to_le_bytes());
    head.extend(1u16.to_le_bytes());
    head.extend(bits.to_le_bytes());
    head.extend([0; 24]);
    let mut file = std::fs::File::create(path).unwrap();
    file.write_all(&head).unwrap();
    file.set_len(54 + pixels).unwrap();
}
