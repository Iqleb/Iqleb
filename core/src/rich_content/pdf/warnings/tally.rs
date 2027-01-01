use super::*;

#[derive(Default)]
pub(in crate::rich_content::pdf) struct OutsideTally {
    pub(super) first_page: u32,
    pub(super) last_page: u32,
    pub(super) pages: u64,
    pub(super) text: u64,
    pub(super) pictures: u64,
}

impl OutsideTally {
    pub(in crate::rich_content::pdf) fn add(&mut self, page: u32, text: u64, pictures: u64) {
        if text + pictures == 0 {
            return;
        }
        if self.pages == 0 {
            self.first_page = page;
        }
        if self.last_page != page {
            self.last_page = page;
            self.pages += 1;
        }
        self.text += text;
        self.pictures += pictures;
    }
}

pub(in crate::rich_content::pdf) struct PageTally {
    pub(super) kind: PageWarning,
    pub(super) first_page: u32,
    pub(super) last_page: u32,
    pub(super) entries: u64,
    pub(super) pages: u64,
    pub(super) count: u64,
    pub(super) collapsed: bool,
}
