use std::path::{Path, PathBuf};

pub struct Shape {
    pub kind: i32,
    pub body: Vec<u8>,
}

fn f64s(values: &[f64]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

fn i32s(values: &[i32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

fn bbox(points: &[(f64, f64)]) -> Vec<u8> {
    let xs = points.iter().map(|p| p.0);
    let ys = points.iter().map(|p| p.1);
    f64s(&[
        xs.clone().fold(f64::MAX, f64::min),
        ys.clone().fold(f64::MAX, f64::min),
        xs.fold(f64::MIN, f64::max),
        ys.fold(f64::MIN, f64::max),
    ])
}

pub fn null() -> Shape {
    Shape {
        kind: 0,
        body: Vec::new(),
    }
}

pub fn point(x: f64, y: f64) -> Shape {
    Shape {
        kind: 1,
        body: f64s(&[x, y]),
    }
}

pub fn point_z(x: f64, y: f64, z: f64, m: Option<f64>) -> Shape {
    let mut values = vec![x, y, z];
    values.extend(m);
    Shape {
        kind: 11,
        body: f64s(&values),
    }
}

pub fn point_m(x: f64, y: f64, m: f64) -> Shape {
    Shape {
        kind: 21,
        body: f64s(&[x, y, m]),
    }
}

pub fn multipoint(points: &[(f64, f64)]) -> Shape {
    let mut body = bbox(points);
    body.extend(i32s(&[points.len() as i32]));
    for (x, y) in points {
        body.extend(f64s(&[*x, *y]));
    }
    Shape { kind: 8, body }
}

fn parted(kind: i32, parts: &[Vec<(f64, f64)>], extra: &[Vec<f64>]) -> Shape {
    let all: Vec<(f64, f64)> = parts.iter().flatten().copied().collect();
    let mut starts = Vec::new();
    let mut next = 0;
    for part in parts {
        starts.push(next);
        next += part.len() as i32;
    }
    let mut body = bbox(&all);
    body.extend(i32s(&[parts.len() as i32, all.len() as i32]));
    body.extend(i32s(&starts));
    for (x, y) in &all {
        body.extend(f64s(&[*x, *y]));
    }
    for block in extra {
        let lo = block.iter().copied().fold(f64::MAX, f64::min);
        let hi = block.iter().copied().fold(f64::MIN, f64::max);
        body.extend(f64s(&[lo, hi]));
        body.extend(f64s(block));
    }
    Shape { kind, body }
}

pub fn polyline(parts: &[Vec<(f64, f64)>]) -> Shape {
    parted(3, parts, &[])
}

pub fn polyline_z(parts: &[Vec<(f64, f64)>], z: &[f64]) -> Shape {
    parted(13, parts, &[z.to_vec()])
}

pub fn polyline_m(parts: &[Vec<(f64, f64)>], m: &[f64]) -> Shape {
    parted(23, parts, &[m.to_vec()])
}

pub fn polygon(rings: &[Vec<(f64, f64)>]) -> Shape {
    parted(5, rings, &[])
}

pub fn raw(kind: i32, body: Vec<u8>) -> Shape {
    Shape { kind, body }
}

pub fn clockwise_square(x: f64, y: f64, side: f64) -> Vec<(f64, f64)> {
    vec![
        (x, y),
        (x, y + side),
        (x + side, y + side),
        (x + side, y),
        (x, y),
    ]
}

pub fn counter_clockwise_square(x: f64, y: f64, side: f64) -> Vec<(f64, f64)> {
    let mut ring = clockwise_square(x, y, side);
    ring.reverse();
    ring
}

fn header(length_bytes: usize, kind: i32) -> Vec<u8> {
    let mut bytes = vec![0u8; 100];
    bytes[0..4].copy_from_slice(&9994i32.to_be_bytes());
    bytes[24..28].copy_from_slice(&((length_bytes / 2) as i32).to_be_bytes());
    bytes[28..32].copy_from_slice(&1000i32.to_le_bytes());
    bytes[32..36].copy_from_slice(&kind.to_le_bytes());
    bytes
}

pub struct Files {
    pub shp: Vec<u8>,
    pub shx: Vec<u8>,
}

pub fn files(file_kind: i32, shapes: &[Shape]) -> Files {
    let mut records = Vec::new();
    let mut entries = Vec::new();
    for (index, shape) in shapes.iter().enumerate() {
        let content_len = 4 + shape.body.len();
        entries.push(((100 + records.len()) / 2, content_len / 2));
        records.extend((index as i32 + 1).to_be_bytes());
        records.extend(((content_len / 2) as i32).to_be_bytes());
        records.extend(shape.kind.to_le_bytes());
        records.extend(&shape.body);
    }
    let mut shp = header(100 + records.len(), file_kind);
    shp.extend(&records);
    let mut shx = header(100 + 8 * entries.len(), file_kind);
    for (offset, length) in entries {
        shx.extend((offset as i32).to_be_bytes());
        shx.extend((length as i32).to_be_bytes());
    }
    Files { shp, shx }
}

pub struct Column {
    pub name: &'static str,
    pub kind: u8,
    pub length: u8,
    pub decimals: u8,
}

pub fn text_column(name: &'static str, length: u8) -> Column {
    Column {
        name,
        kind: b'C',
        length,
        decimals: 0,
    }
}

pub fn number_column(name: &'static str, length: u8) -> Column {
    Column {
        name,
        kind: b'N',
        length,
        decimals: 0,
    }
}

pub fn dbf(driver: u8, columns: &[Column], rows: &[(bool, Vec<Vec<u8>>)]) -> Vec<u8> {
    let record_len = 1 + columns.iter().map(|c| usize::from(c.length)).sum::<usize>();
    let header_len = 32 + 32 * columns.len() + 1;
    let mut bytes = vec![0u8; 32];
    bytes[0] = 0x03;
    bytes[1..4].copy_from_slice(&[26, 10, 30]);
    bytes[4..8].copy_from_slice(&(rows.len() as u32).to_le_bytes());
    bytes[8..10].copy_from_slice(&(header_len as u16).to_le_bytes());
    bytes[10..12].copy_from_slice(&(record_len as u16).to_le_bytes());
    bytes[29] = driver;
    for column in columns {
        let mut descriptor = [0u8; 32];
        descriptor[..column.name.len()].copy_from_slice(column.name.as_bytes());
        descriptor[11] = column.kind;
        descriptor[16] = column.length;
        descriptor[17] = column.decimals;
        bytes.extend(descriptor);
    }
    bytes.push(0x0D);
    for (deleted, cells) in rows {
        bytes.push(if *deleted { 0x2A } else { 0x20 });
        for (cell, column) in cells.iter().zip(columns) {
            let mut padded = cell.clone();
            if column.kind == b'N' {
                let mut right = vec![b' '; usize::from(column.length).saturating_sub(cell.len())];
                right.extend(cell);
                padded = right;
            } else {
                padded.resize(usize::from(column.length), b' ');
            }
            bytes.extend(padded);
        }
    }
    bytes.push(0x1A);
    bytes
}

pub fn live(cells: &[&[u8]]) -> (bool, Vec<Vec<u8>>) {
    (false, cells.iter().map(|c| c.to_vec()).collect())
}

pub fn deleted(cells: &[&[u8]]) -> (bool, Vec<Vec<u8>>) {
    (true, cells.iter().map(|c| c.to_vec()).collect())
}

pub struct Bundle {
    pub dir: tempfile::TempDir,
    pub shp: PathBuf,
}

impl Bundle {
    pub fn new(shapes: &Files, dbf_bytes: &[u8]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let shp = dir.path().join("layer.shp");
        std::fs::write(&shp, &shapes.shp).unwrap();
        std::fs::write(dir.path().join("layer.shx"), &shapes.shx).unwrap();
        std::fs::write(dir.path().join("layer.dbf"), dbf_bytes).unwrap();
        Self { dir, shp }
    }

    pub fn with(self, extension: &str, bytes: &[u8]) -> Self {
        std::fs::write(self.dir.path().join(format!("layer.{extension}")), bytes).unwrap();
        self
    }

    pub fn without(self, extension: &str) -> Self {
        std::fs::remove_file(self.dir.path().join(format!("layer.{extension}"))).unwrap();
        self
    }
}

pub fn simple_dbf(count: usize) -> Vec<u8> {
    let rows: Vec<_> = (0..count)
        .map(|i| {
            live(&[
                format!("f{}", i + 1).as_bytes(),
                (i + 1).to_string().as_bytes(),
            ])
        })
        .collect();
    dbf(
        0x03,
        &[text_column("NAME", 8), number_column("ID", 4)],
        &rows,
    )
}

pub const WGS84_PRJ: &str = "GEOGCS[\"GCS_WGS_1984\",DATUM[\"D_WGS_1984\",SPHEROID[\"WGS_1984\",6378137.0,298.257223563]],PRIMEM[\"Greenwich\",0.0],UNIT[\"Degree\",0.0174532925199433]]";

pub const UTM_PRJ: &str = "PROJCS[\"WGS_1984_UTM_Zone_37N\",GEOGCS[\"GCS_WGS_1984\",DATUM[\"D_WGS_1984\",SPHEROID[\"WGS_1984\",6378137.0,298.257223563]],PRIMEM[\"Greenwich\",0.0],UNIT[\"Degree\",0.0174532925199433]],PROJECTION[\"Transverse_Mercator\"],UNIT[\"Meter\",1.0]]";

pub fn convert_text(
    shp: &Path,
    to: iqleb_core::OutputFormat,
) -> Result<String, iqleb_core::IqlebError> {
    super::support::convert_file(shp, to)
        .map(|(output, _)| std::fs::read_to_string(output).unwrap())
}
