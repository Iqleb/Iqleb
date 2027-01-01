use super::memory_tests::file;
use super::records::Record;
use super::*;

fn budget(path: &Path) -> Budget {
    Budget::new(path, u64::MAX)
}

fn seeded_records(count: usize) -> tempfile::NamedTempFile {
    let rows: String = (0..count)
        .map(|index| {
            let name = index * 7 % count;
            format!("<r{name} xmlns:n=\"urn:{name}\"><v>{index}</v></r{name}><r{name}/>")
        })
        .collect();
    file(&rows)
}

#[test]
fn the_census_keeps_each_name_once_in_file_order() {
    let file = seeded_records(5);
    let found = census(file.path(), &budget(file.path())).expect("the census of the records");
    assert_eq!(found.root_children.len(), 5);
    assert_eq!(
        found.namespaces,
        ["urn:0", "urn:2", "urn:4", "urn:1", "urn:3"]
    );
    assert_eq!(found.candidates, ["r0", "r2", "r4", "r1", "r3"]);
}

#[test]
fn the_census_names_the_text_of_the_root_once() {
    let file = tempfile::NamedTempFile::new().expect("create the records");
    std::fs::write(file.path(), r#"<a x="1"/><b y="1">t<c/>u<c/> </b>"#)
        .expect("write the records");
    let found = census(file.path(), &budget(file.path())).expect("the census of the records");
    assert_eq!(found.root_values, ["@x", "@y", "#text"]);
}

#[test]
fn shape_work_grows_linearly() {
    let run = |count: usize| {
        let names: String = (0..count).map(|name| format!("<e{name}/>")).collect();
        let file = file(&format!("<row>{names}</row>"));
        STEPS.with(|steps| steps.set(0));
        let found =
            shape(file.path(), "row", &budget(file.path())).expect("the shape of the records");
        assert_eq!(found.empty.len(), count);
        STEPS.with(|steps| steps.get())
    };
    let (small, large) = (run(30), run(240));
    assert!(
        small > 0 && large <= 9 * small,
        "{small} then {large} steps"
    );
}

#[test]
fn only_elements_that_never_hold_a_value_are_listed_as_empty() {
    let parts = [
        "a", "b", "a/b", "ab", "a-b", "a/b/c", "ab/c", "a@k", "a/b@k", "a.b",
    ];
    for chosen in 0..1usize << parts.len() {
        let mut columns = Columns::default();
        let mut empty = BTreeSet::new();
        for (index, part) in parts.iter().enumerate() {
            if chosen >> index & 1 == 1 {
                if part.contains('@') || index % 3 == 1 {
                    columns
                        .learn(
                            &Record {
                                values: vec![((*part).to_owned(), Some(String::new()))],
                                mixed: 0,
                                charge: budget(Path::new("a.xml")).reserve(STAGE, 0).unwrap(),
                            },
                            Path::new("a.xml"),
                            "row",
                            &mut budget(Path::new("a.xml")).reserve(STAGE, 0).unwrap(),
                        )
                        .expect("learn the column");
                } else {
                    empty.insert((*part).to_owned());
                }
            }
        }
        let names: Vec<&String> = columns.names.iter().chain(&empty).collect();
        let expected: Vec<String> = empty
            .iter()
            .filter(|path| {
                !names.iter().any(|name| {
                    name.starts_with(&format!("{path}/")) || name.starts_with(&format!("{path}@"))
                })
            })
            .cloned()
            .collect();
        assert_eq!(always_empty(&empty, &columns), expected, "{names:?}");
    }
}
