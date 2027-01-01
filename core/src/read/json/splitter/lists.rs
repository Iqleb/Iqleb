use crate::note::{listed, quoted, LISTED_COLUMNS};
use crate::read::dimensions::group_digits;
use crate::{Note, NoteDetail, NoteKind};

#[derive(Default)]
pub(super) struct OtherMembers {
    first_names: Vec<String>,
    count: usize,
}

impl OtherMembers {
    pub(super) fn add(&mut self, key: &str) {
        if self.first_names.len() < LISTED_COLUMNS {
            self.first_names.push(quoted(key));
        }
        self.count += 1;
    }

    pub(super) fn note(&self) -> Option<Note> {
        (self.count > 0).then(|| {
            Note::new(
                format!(
                    "{} other member{} of the top-level JSON object {} not converted ({}).",
                    group_digits(self.count as u64),
                    if self.count == 1 { "" } else { "s" },
                    if self.count == 1 { "was" } else { "were" },
                    listed((0..self.count).map(|at| self.first_names[at].clone()), ", ")
                ),
                NoteDetail {
                    count: Some(self.count as u64),
                    ..NoteDetail::new(NoteKind::JsonMembersLeftOut)
                },
            )
        })
    }
}

#[derive(Default)]
pub(super) struct ObjectLists {
    largest: Option<(String, u64)>,
    largest_at: usize,
    first_names: Vec<String>,
    count: usize,
}

impl ObjectLists {
    pub(super) fn add(&mut self, key: String, objects: u64) {
        if objects == 0 {
            return;
        }
        if self.first_names.len() <= LISTED_COLUMNS {
            self.first_names.push(quoted(&key));
        }
        if self.largest.as_ref().is_none_or(|(_, n)| objects > *n) {
            self.largest = Some((key, objects));
            self.largest_at = self.count;
        }
        self.count += 1;
    }

    pub(super) fn largest(mut self) -> Option<(String, Option<Note>)> {
        let (key, _) = self.largest?;
        if self.largest_at < self.first_names.len() {
            self.first_names.remove(self.largest_at);
        }
        let others = self.count - 1;
        let names = &self.first_names;
        let note = (others > 0).then(|| {
            Note::new(
                format!(
                    "Left out {} other array{} of objects ({}): Iqleb reads one array from a JSON file.",
                    group_digits(others as u64),
                    if others == 1 { "" } else { "s" },
                    listed((0..others).map(|at| names[at].clone()), ", ")
                ),
                NoteDetail {
                    count: Some(others as u64),
                    ..NoteDetail::new(NoteKind::JsonListsLeftOut)
                },
            )
        });
        Some((key, note))
    }
}
