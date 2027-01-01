use std::path::PathBuf;

use rusqlite::{params, Connection};

pub struct Gpkg {
    pub dir: tempfile::TempDir,
    pub path: PathBuf,
    pub conn: Connection,
}

fn le_f64(value: f64) -> Vec<u8> {
    value.to_le_bytes().to_vec()
}

fn header(order: u8, code: u32) -> Vec<u8> {
    let mut bytes = vec![order];
    bytes.extend(if order == 1 {
        code.to_le_bytes()
    } else {
        code.to_be_bytes()
    });
    bytes
}

pub fn wkb_point(x: f64, y: f64) -> Vec<u8> {
    let mut bytes = header(1, 1);
    bytes.extend(le_f64(x));
    bytes.extend(le_f64(y));
    bytes
}

pub fn wkb_point_z(x: f64, y: f64, z: f64) -> Vec<u8> {
    let mut bytes = header(1, 1001);
    for value in [x, y, z] {
        bytes.extend(le_f64(value));
    }
    bytes
}

pub fn wkb_point_big_endian(x: f64, y: f64) -> Vec<u8> {
    let mut bytes = header(0, 1);
    bytes.extend(x.to_be_bytes());
    bytes.extend(y.to_be_bytes());
    bytes
}

pub fn wkb_empty_point() -> Vec<u8> {
    let mut bytes = header(1, 1);
    bytes.extend(le_f64(f64::NAN));
    bytes.extend(le_f64(f64::NAN));
    bytes
}

fn points(list: &[(f64, f64)]) -> Vec<u8> {
    let mut bytes = (list.len() as u32).to_le_bytes().to_vec();
    for (x, y) in list {
        bytes.extend(le_f64(*x));
        bytes.extend(le_f64(*y));
    }
    bytes
}

pub fn wkb_linestring(list: &[(f64, f64)]) -> Vec<u8> {
    let mut bytes = header(1, 2);
    bytes.extend(points(list));
    bytes
}

pub fn wkb_polygon(rings: &[Vec<(f64, f64)>]) -> Vec<u8> {
    let mut bytes = header(1, 3);
    bytes.extend((rings.len() as u32).to_le_bytes());
    for ring in rings {
        bytes.extend(points(ring));
    }
    bytes
}

pub fn wkb_multi(code: u32, members: &[Vec<u8>]) -> Vec<u8> {
    let mut bytes = header(1, code);
    bytes.extend((members.len() as u32).to_le_bytes());
    for member in members {
        bytes.extend(member);
    }
    bytes
}

pub fn blob(srs_id: i32, wkb: &[u8]) -> Vec<u8> {
    let mut bytes = vec![b'G', b'P', 0, 0x01];
    bytes.extend(srs_id.to_le_bytes());
    bytes.extend(wkb);
    bytes
}

pub fn blob_with_flags(flags: u8, extra: &[u8], wkb: &[u8]) -> Vec<u8> {
    let mut bytes = vec![b'G', b'P', 0, flags];
    bytes.extend(4326i32.to_le_bytes());
    bytes.extend(extra);
    bytes.extend(wkb);
    bytes
}

impl Gpkg {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("layers.gpkg");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "PRAGMA application_id = 1196444487;
             CREATE TABLE gpkg_spatial_ref_sys (srs_name TEXT NOT NULL, srs_id INTEGER PRIMARY KEY, organization TEXT NOT NULL, organization_coordsys_id INTEGER NOT NULL, definition TEXT NOT NULL, description TEXT);
             INSERT INTO gpkg_spatial_ref_sys VALUES ('WGS 84', 4326, 'EPSG', 4326, 'GEOGCS[\"WGS 84\"]', NULL);
             INSERT INTO gpkg_spatial_ref_sys VALUES ('WebMercator', 3857, 'EPSG', 3857, 'PROJCS[\"WGS 84 / Pseudo-Mercator\"]', NULL);
             INSERT INTO gpkg_spatial_ref_sys VALUES ('Undefined Cartesian SRS', -1, 'NONE', -1, 'undefined', NULL);
             INSERT INTO gpkg_spatial_ref_sys VALUES ('Undefined geographic SRS', 0, 'NONE', 0, 'undefined', NULL);
             CREATE TABLE gpkg_contents (table_name TEXT NOT NULL PRIMARY KEY, data_type TEXT NOT NULL, identifier TEXT, description TEXT DEFAULT '', last_change DATETIME NOT NULL DEFAULT '2026-10-30T00:00:00.000Z', min_x DOUBLE, min_y DOUBLE, max_x DOUBLE, max_y DOUBLE, srs_id INTEGER);
             CREATE TABLE gpkg_geometry_columns (table_name TEXT NOT NULL, column_name TEXT NOT NULL, geometry_type_name TEXT NOT NULL, srs_id INTEGER NOT NULL, z TINYINT NOT NULL, m TINYINT NOT NULL);",
        )
        .unwrap();
        Self { dir, path, conn }
    }

    pub fn features(&self, table: &str, column: &str, srs_id: i32, extra_columns: &str) {
        self.conn
            .execute_batch(&format!(
                "CREATE TABLE \"{table}\" (fid INTEGER PRIMARY KEY AUTOINCREMENT, \"{column}\" BLOB{extra_columns});
                 INSERT INTO gpkg_contents (table_name, data_type, identifier, srs_id) VALUES ('{table}', 'features', '{table}', {srs_id});
                 INSERT INTO gpkg_geometry_columns VALUES ('{table}', '{column}', 'GEOMETRY', {srs_id}, 0, 0);"
            ))
            .unwrap();
    }

    pub fn insert(&self, table: &str, column: &str, geometry: Option<Vec<u8>>, name: &str) {
        self.conn
            .execute(
                &format!("INSERT INTO \"{table}\" (\"{column}\", name) VALUES (?1, ?2)"),
                params![geometry, name],
            )
            .unwrap();
    }

    pub fn simple(srs_id: i32, rows: Vec<Option<Vec<u8>>>) -> Self {
        let gpkg = Self::new();
        gpkg.features("places", "geom", srs_id, ", name TEXT");
        for (index, geometry) in rows.into_iter().enumerate() {
            gpkg.insert("places", "geom", geometry, &format!("p{}", index + 1));
        }
        gpkg
    }

    pub fn close(self) -> (tempfile::TempDir, PathBuf) {
        drop(self.conn);
        (self.dir, self.path)
    }
}
