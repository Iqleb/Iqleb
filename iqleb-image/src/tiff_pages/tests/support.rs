use super::*;

pub(super) fn write_fixture(bytes: &[u8], name: &str) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    std::fs::write(&path, bytes).unwrap();
    (dir, path)
}

pub(super) struct JpegPage<'a> {
    pub(super) size: (u32, u32),
    pub(super) chunk: (u32, u32),
    pub(super) tiled: bool,
    pub(super) photometric: u16,
    pub(super) samples: u16,
    pub(super) extra: Option<u16>,
    pub(super) chunks: Vec<&'a [u8]>,
}

impl JpegPage<'_> {
    pub(super) fn bytes(&self) -> Vec<u8> {
        let mut out = b"II\x2a\0\x08\0\0\0".to_vec();
        let mut offsets = Vec::new();
        for chunk in &self.chunks {
            offsets.push(out.len() as u32);
            out.extend_from_slice(chunk);
        }
        let mut list = |values: Vec<u32>| {
            let at = out.len() as u32;
            out.extend(values.iter().flat_map(|value| value.to_le_bytes()));
            if values.len() == 1 {
                values[0]
            } else {
                at
            }
        };
        let count = self.chunks.len() as u32;
        let offsets = list(offsets);
        let counts = list(self.chunks.iter().map(|chunk| chunk.len() as u32).collect());
        let bits = out.len() as u32;
        for _ in 0..self.samples {
            out.extend_from_slice(&8u16.to_le_bytes());
        }
        let mut entries = vec![
            (256u16, 4u16, 1u32, self.size.0),
            (257, 4, 1, self.size.1),
            (258, 3, u32::from(self.samples), bits),
            (259, 3, 1, 7),
            (262, 3, 1, u32::from(self.photometric)),
            (277, 3, 1, u32::from(self.samples)),
        ];
        entries.extend(self.extra.map(|extra| (338, 3, 1, u32::from(extra))));
        if self.tiled {
            entries.extend([
                (322, 4, 1, self.chunk.0),
                (323, 4, 1, self.chunk.1),
                (324, 4, count, offsets),
                (325, 4, count, counts),
            ]);
        } else {
            entries.extend([
                (273, 4, count, offsets),
                (278, 4, 1, self.chunk.1),
                (279, 4, count, counts),
            ]);
        }
        fixture::with_directory(out, entries)
    }
}

pub(super) fn assert_refused_everywhere(bytes: &[u8], expected: &str) {
    let (_dir, path) = write_fixture(bytes, "refused.tiff");
    for (route, error) in [
        ("path", crate::decode_from_path(&path).err()),
        ("memory", crate::decode_from_memory(bytes).err()),
        (
            "summary",
            crate::read_summary_from_path(&path, Some(0)).err(),
        ),
        ("inspect", crate::inspect_summary(&path, None).err()),
    ] {
        assert!(
            matches!(&error, Some(ImageError::UnsupportedTiffPage { page: 1, variant, .. }) if variant == expected),
            "{route}: {error:?}"
        );
    }
}
