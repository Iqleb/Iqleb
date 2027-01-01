use super::support::{refusal, rows};

struct PeopleReaderSeed {
    seed: u64,
}

impl PeopleReaderSeed {
    fn calendar(&self, body: &str) -> String {
        format!("BEGIN:VCALENDAR\n{body}END:VCALENDAR\n")
    }

    fn event(&self, properties: usize) -> String {
        const PIECES: [&str; 4] = ["a:\n", "b;x:\n", "c:d\n", "SUMMARY:e\n"];
        let mut state = self.seed;
        let mut body = String::from("BEGIN:VEVENT\n");
        for _ in 0..properties {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            body.push_str(PIECES[(state >> 62) as usize]);
        }
        body.push_str("END:VEVENT\n");
        self.calendar(&body)
    }

    fn parts(&self, count: usize) -> String {
        let body: String = (0..count)
            .map(|at| {
                let kind = format!("X-{:0100}", self.seed + at as u64);
                format!("BEGIN:{kind}\nEND:{kind}\n")
            })
            .collect();
        self.calendar(&format!("{body}BEGIN:VEVENT\nSUMMARY:e\nEND:VEVENT\n"))
    }
}

#[test]
fn the_first_seeded_family_is_refused_before_it_is_held() {
    let dir = tempfile::tempdir().unwrap();
    let source = PeopleReaderSeed { seed: 1 }.event(1_500_000);
    let error = refusal(dir.path(), "a.ics", source);
    assert!(error.contains("which Iqleb refuses"), "{error}");
}

#[test]
fn the_second_seeded_family_is_refused_before_it_is_held() {
    let dir = tempfile::tempdir().unwrap();
    let source = PeopleReaderSeed { seed: 1 }.parts(20_000);
    let error = refusal(dir.path(), "b.ics", source);
    assert!(error.contains("which Iqleb refuses"), "{error}");
}

#[test]
fn large_ordinary_calendars_still_convert() {
    let dir = tempfile::tempdir().unwrap();
    let seed = PeopleReaderSeed { seed: 1 };
    rows(dir.path(), "c.ics", seed.event(200_000), None).unwrap();
    rows(dir.path(), "d.ics", seed.parts(2_000), None).unwrap();
}
