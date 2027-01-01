use std::collections::{HashMap, HashSet};

use super::contains;
use super::markers::is_missing_marker;
use crate::IqlebError;

#[derive(Default)]
pub(crate) struct LateColumns {
    pub(crate) forced: Vec<String>,
    pub(super) seen: HashSet<String>,
    pub(crate) markers: Vec<(String, String)>,
    pub(crate) lines: Vec<(String, u64)>,
    pub(super) positions: HashMap<String, usize>,
}

impl LateColumns {
    pub(crate) fn absorb(&mut self, error: &IqlebError, keep: impl Fn(&String) -> bool) -> bool {
        let fresh: Vec<String> = error
            .recoverable_columns()
            .into_iter()
            .filter(|c| keep(c) && !contains(&self.seen, c))
            .collect();
        if fresh.is_empty() {
            return false;
        }
        self.lines.extend(
            error
                .rejected_line()
                .into_iter()
                .flat_map(|line| fresh.iter().map(move |c| (c.clone(), line))),
        );
        for cell in error.rejected_cells() {
            if keep(&cell.column) && !contains(&self.seen, &cell.column) {
                self.positions.insert(cell.column.clone(), cell.position);
                if is_missing_marker(&cell.value) {
                    self.markers.push((cell.column.clone(), cell.value.clone()));
                }
            }
        }
        self.seen.extend(fresh.iter().cloned());
        self.forced.extend(fresh);
        true
    }
}
