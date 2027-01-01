use super::support::{both, dot, read_all, write, Image};

const ROOT: u32 = 20;
const ROOT_SECTORS: usize = 40;
const RECORDS_PER_SECTOR: usize = 20;

fn name_part(text: &str, more: bool) -> Vec<u8> {
    let head = [b'N', b'M', 5 + text.len() as u8, 1, u8::from(more)];
    [&head, text.as_bytes()].concat()
}

fn with_system_use(mut record: Vec<u8>, system_use: &[u8]) -> Vec<u8> {
    record.extend_from_slice(system_use);
    if !record.len().is_multiple_of(2) {
        record.push(0);
    }
    record[0] = record.len() as u8;
    record
}

#[test]
fn a_long_directory_with_continued_rock_ridge_names_is_read_in_full() {
    let size = (ROOT_SECTORS * 2048) as u32;
    let area = ROOT + ROOT_SECTORS as u32;
    let mut image = Image::new(&[], ROOT);
    image.sectors[16][156..190].copy_from_slice(&dot(ROOT, size, 0));
    let mut names = Vec::new();
    let mut continued = Vec::new();
    for sector in 0..ROOT_SECTORS {
        let mut records = Vec::new();
        if sector == 0 {
            let marker = [b'S', b'P', 7, 1, 0xbe, 0xef, 0];
            records.extend(with_system_use(dot(ROOT, size, 0), &marker));
            records.extend(dot(ROOT, size, 1));
        }
        for index in 0..RECORDS_PER_SECTOR {
            let number = sector * RECORDS_PER_SECTOR + index;
            let end = format!("{number:04}.txt");
            let rest = name_part(&end, false);
            let place = [
                both(area + (continued.len() / 2048) as u32),
                both((continued.len() % 2048) as u32),
                both(rest.len() as u32),
            ];
            let system_use = [
                name_part("photo-", true),
                [b'C', b'E', 28, 1].to_vec(),
                place.concat(),
            ];
            let record = super::support::dir_record(&super::support::file(
                &format!("F{number:04}.;1"),
                0,
                0,
            ));
            records.extend(with_system_use(record, &system_use.concat()));
            continued.extend(rest);
            names.push(format!("photo-{end}"));
        }
        image.put(ROOT + sector as u32, records);
    }
    for (index, bytes) in continued.chunks(2048).enumerate() {
        image.put(area + index as u32, bytes.to_vec());
    }
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "long.iso", &image.bytes());

    let listed = read_all(&path).unwrap();

    assert_eq!(
        listed.iter().map(|item| item.name()).collect::<Vec<_>>(),
        names
    );
}
