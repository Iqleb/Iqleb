use super::*;

fn header(len: usize) -> Vec<u8> {
    let mut out = FILE_CODE.to_be_bytes().to_vec();
    out.resize(24, 0);
    out.extend((len as u32 / 2).to_be_bytes());
    out.extend(VERSION.to_le_bytes());
    out.extend(8_i32.to_le_bytes());
    out.resize(HEADER_BYTES as usize, 0);
    out
}

fn record(points: usize) -> Vec<u8> {
    let mut content = 8_i32.to_le_bytes().to_vec();
    content.extend([0; 32]);
    content.extend((points as i32).to_le_bytes());
    content.extend(vec![0; points * 16]);
    let mut out = 1_i32.to_be_bytes().to_vec();
    out.extend((content.len() as u32 / 2).to_be_bytes());
    out.extend(content);
    out
}

fn read(points: &[usize], order: &[usize]) -> (u64, Result<usize, IqlebError>) {
    let mut shp = header(0);
    let mut entries = Vec::new();
    for points in points {
        let record = record(*points);
        entries.push([
            (shp.len() as u32 / 2).to_be_bytes(),
            (record.len() as u32 / 2 - 4).to_be_bytes(),
        ]);
        shp.extend(record);
    }
    let mut shx = header(0);
    for at in order {
        shx.extend(entries[*at].concat());
    }
    let dir = tempfile::tempdir().unwrap();
    let (shp_path, shx_path) = (dir.path().join("in.shp"), dir.path().join("in.shx"));
    std::fs::write(&shp_path, shp).unwrap();
    std::fs::write(&shx_path, shx).unwrap();
    let mut shapes =
        Shapes::open(&shp_path, &shx_path, 8, &Budget::new(&shp_path, 1 << 30)).unwrap();
    let mut vertices = Vertices::default();
    STEPS.with(|steps| steps.set(0));
    let result = order
        .iter()
        .try_for_each(|_| shapes.next(&mut vertices).map(drop))
        .map(|()| order.len());
    (STEPS.with(|steps| steps.get()), result)
}

fn shapefile_reader_family(seed: usize, n: usize) -> (Vec<usize>, Vec<usize>) {
    let order = (0..n).map(|at| at * seed % 3).collect();
    (vec![n, n, n], order)
}

#[test]
fn record_steps_are_linear_in_the_count() {
    for seed in 0..3 {
        let steps = |n| {
            let (points, order) = shapefile_reader_family(seed, n);
            read(&points, &order).0
        };
        let (small, large) = (steps(100), steps(800));
        assert!(small > 0);
        assert!(large <= 8 * small + 4096, "seed {seed}: {small} -> {large}");
    }
}

#[test]
fn the_reader_family_reads_at_the_limit_and_not_past_it() {
    let points = [3, 0, 5, 1];
    for order in [[0, 1, 2, 3], [3, 1, 0, 2]] {
        assert_eq!(read(&points, &order).1.unwrap(), 4);
    }
    let error = read(&points, &[0, 1, 2, 3, 1]).1.unwrap_err();
    assert!(
        error
            .to_string()
            .contains("record 5: the index does not match the .shp"),
        "{error}"
    );
}
