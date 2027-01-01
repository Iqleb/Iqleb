use super::Inspection;
use crate::format::{Family, InputFormat};
use crate::stats::{StatsScope, StatsSource};

impl Inspection {
    pub(super) fn empty(format: InputFormat, family: Family) -> Self {
        Self {
            format,
            family,
            columns: vec![],
            row_count: None,
            sample: vec![],
            sheet_names: vec![],
            inspected_sheet: None,
            looks_non_tabular: false,
            suggested_delimiter: None,
            notes: vec![],
            note_details: vec![],
            stats_scope: StatsScope {
                source: StatsSource::Scan,
                rows: 0,
                complete: true,
                gaps: None,
            },
            image: None,
            document: None,
            pdf: None,
            audio: None,
            subtitle: None,
            archive: None,
            video: None,
            font: None,
            presentation: None,
            model: None,
        }
    }
}
