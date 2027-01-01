const FIRST_PACKED: u16 = 0x400;
const SECOND_RANGE: u16 = 128;
const FIRST_CODES: &str =
    "eng fra deu ita nld swe spa dan por nor heb jpn ara fin ell isl mlt tur hrv zho \
    urd hin tha kor lit pol hun est lav smi fao fas rus zho nld gle sqi ron ces slk \
    slv yid srp mkd bul ukr bel uzb kaz aze aze hye kat ron kir tgk tuk mon mon pus \
    kur kas snd bod nep san mar ben asm guj pan ori mal kan tam tel sin mya khm lao \
    vie ind tgl msa msa amh tir orm som swa kin run nya mlg epo";
const SECOND_CODES: &str =
    "cym eus cat lat que grn aym tat uig dzo jav sun glg afr bre iku gla glv gle ton \
    grc kal aze";

pub(super) fn language(stored: u16, quicktime: bool) -> Option<String> {
    if quicktime && stored < FIRST_PACKED {
        let (codes, place) = match stored.checked_sub(SECOND_RANGE) {
            Some(second) => (SECOND_CODES, second),
            None => (FIRST_CODES, stored),
        };
        return codes.split(' ').nth(usize::from(place)).map(str::to_string);
    }
    let code: String = [10, 5, 0]
        .iter()
        .map(|shift| char::from((((stored >> shift) & 0x1F) as u8).wrapping_add(0x60)))
        .collect();
    (code.chars().all(|c| c.is_ascii_lowercase()) && code != "und").then_some(code)
}
