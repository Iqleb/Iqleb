#[cfg(test)]
mod tests;

pub(super) const MAX_LANGUAGE_TAG_BYTES: usize = 128;

const ISO_639_1: [([u8; 2], [u8; 3]); 190] = [
    (*b"aa", *b"aar"),
    (*b"ab", *b"abk"),
    (*b"ae", *b"ave"),
    (*b"af", *b"afr"),
    (*b"ak", *b"aka"),
    (*b"am", *b"amh"),
    (*b"an", *b"arg"),
    (*b"ar", *b"ara"),
    (*b"as", *b"asm"),
    (*b"av", *b"ava"),
    (*b"ay", *b"aym"),
    (*b"az", *b"aze"),
    (*b"ba", *b"bak"),
    (*b"be", *b"bel"),
    (*b"bg", *b"bul"),
    (*b"bh", *b"bih"),
    (*b"bi", *b"bis"),
    (*b"bm", *b"bam"),
    (*b"bn", *b"ben"),
    (*b"bo", *b"bod"),
    (*b"br", *b"bre"),
    (*b"bs", *b"bos"),
    (*b"ca", *b"cat"),
    (*b"ce", *b"che"),
    (*b"ch", *b"cha"),
    (*b"co", *b"cos"),
    (*b"cr", *b"cre"),
    (*b"cs", *b"ces"),
    (*b"cu", *b"chu"),
    (*b"cv", *b"chv"),
    (*b"cy", *b"cym"),
    (*b"da", *b"dan"),
    (*b"de", *b"deu"),
    (*b"dv", *b"div"),
    (*b"dz", *b"dzo"),
    (*b"ee", *b"ewe"),
    (*b"el", *b"ell"),
    (*b"en", *b"eng"),
    (*b"eo", *b"epo"),
    (*b"es", *b"spa"),
    (*b"et", *b"est"),
    (*b"eu", *b"eus"),
    (*b"fa", *b"fas"),
    (*b"ff", *b"ful"),
    (*b"fi", *b"fin"),
    (*b"fj", *b"fij"),
    (*b"fo", *b"fao"),
    (*b"fr", *b"fra"),
    (*b"fy", *b"fry"),
    (*b"ga", *b"gle"),
    (*b"gd", *b"gla"),
    (*b"gl", *b"glg"),
    (*b"gn", *b"grn"),
    (*b"gu", *b"guj"),
    (*b"gv", *b"glv"),
    (*b"ha", *b"hau"),
    (*b"he", *b"heb"),
    (*b"hi", *b"hin"),
    (*b"ho", *b"hmo"),
    (*b"hr", *b"hrv"),
    (*b"ht", *b"hat"),
    (*b"hu", *b"hun"),
    (*b"hy", *b"hye"),
    (*b"hz", *b"her"),
    (*b"ia", *b"ina"),
    (*b"id", *b"ind"),
    (*b"ie", *b"ile"),
    (*b"ig", *b"ibo"),
    (*b"ii", *b"iii"),
    (*b"ik", *b"ipk"),
    (*b"in", *b"ind"),
    (*b"io", *b"ido"),
    (*b"is", *b"isl"),
    (*b"it", *b"ita"),
    (*b"iu", *b"iku"),
    (*b"iw", *b"heb"),
    (*b"ja", *b"jpn"),
    (*b"ji", *b"yid"),
    (*b"jv", *b"jav"),
    (*b"jw", *b"jav"),
    (*b"ka", *b"kat"),
    (*b"kg", *b"kon"),
    (*b"ki", *b"kik"),
    (*b"kj", *b"kua"),
    (*b"kk", *b"kaz"),
    (*b"kl", *b"kal"),
    (*b"km", *b"khm"),
    (*b"kn", *b"kan"),
    (*b"ko", *b"kor"),
    (*b"kr", *b"kau"),
    (*b"ks", *b"kas"),
    (*b"ku", *b"kur"),
    (*b"kv", *b"kom"),
    (*b"kw", *b"cor"),
    (*b"ky", *b"kir"),
    (*b"la", *b"lat"),
    (*b"lb", *b"ltz"),
    (*b"lg", *b"lug"),
    (*b"li", *b"lim"),
    (*b"ln", *b"lin"),
    (*b"lo", *b"lao"),
    (*b"lt", *b"lit"),
    (*b"lu", *b"lub"),
    (*b"lv", *b"lav"),
    (*b"mg", *b"mlg"),
    (*b"mh", *b"mah"),
    (*b"mi", *b"mri"),
    (*b"mk", *b"mkd"),
    (*b"ml", *b"mal"),
    (*b"mn", *b"mon"),
    (*b"mo", *b"ron"),
    (*b"mr", *b"mar"),
    (*b"ms", *b"msa"),
    (*b"mt", *b"mlt"),
    (*b"my", *b"mya"),
    (*b"na", *b"nau"),
    (*b"nb", *b"nob"),
    (*b"nd", *b"nde"),
    (*b"ne", *b"nep"),
    (*b"ng", *b"ndo"),
    (*b"nl", *b"nld"),
    (*b"nn", *b"nno"),
    (*b"no", *b"nor"),
    (*b"nr", *b"nbl"),
    (*b"nv", *b"nav"),
    (*b"ny", *b"nya"),
    (*b"oc", *b"oci"),
    (*b"oj", *b"oji"),
    (*b"om", *b"orm"),
    (*b"or", *b"ori"),
    (*b"os", *b"oss"),
    (*b"pa", *b"pan"),
    (*b"pi", *b"pli"),
    (*b"pl", *b"pol"),
    (*b"ps", *b"pus"),
    (*b"pt", *b"por"),
    (*b"qu", *b"que"),
    (*b"rm", *b"roh"),
    (*b"rn", *b"run"),
    (*b"ro", *b"ron"),
    (*b"ru", *b"rus"),
    (*b"rw", *b"kin"),
    (*b"sa", *b"san"),
    (*b"sc", *b"srd"),
    (*b"sd", *b"snd"),
    (*b"se", *b"sme"),
    (*b"sg", *b"sag"),
    (*b"sh", *b"hbs"),
    (*b"si", *b"sin"),
    (*b"sk", *b"slk"),
    (*b"sl", *b"slv"),
    (*b"sm", *b"smo"),
    (*b"sn", *b"sna"),
    (*b"so", *b"som"),
    (*b"sq", *b"sqi"),
    (*b"sr", *b"srp"),
    (*b"ss", *b"ssw"),
    (*b"st", *b"sot"),
    (*b"su", *b"sun"),
    (*b"sv", *b"swe"),
    (*b"sw", *b"swa"),
    (*b"ta", *b"tam"),
    (*b"te", *b"tel"),
    (*b"tg", *b"tgk"),
    (*b"th", *b"tha"),
    (*b"ti", *b"tir"),
    (*b"tk", *b"tuk"),
    (*b"tl", *b"tgl"),
    (*b"tn", *b"tsn"),
    (*b"to", *b"ton"),
    (*b"tr", *b"tur"),
    (*b"ts", *b"tso"),
    (*b"tt", *b"tat"),
    (*b"tw", *b"twi"),
    (*b"ty", *b"tah"),
    (*b"ug", *b"uig"),
    (*b"uk", *b"ukr"),
    (*b"ur", *b"urd"),
    (*b"uz", *b"uzb"),
    (*b"ve", *b"ven"),
    (*b"vi", *b"vie"),
    (*b"vo", *b"vol"),
    (*b"wa", *b"wln"),
    (*b"wo", *b"wol"),
    (*b"xh", *b"xho"),
    (*b"yi", *b"yid"),
    (*b"yo", *b"yor"),
    (*b"za", *b"zha"),
    (*b"zh", *b"zho"),
    (*b"zu", *b"zul"),
];

const GRANDFATHERED: [(&str, [u8; 3]); 20] = [
    ("art-lojban", *b"jbo"),
    ("i-ami", *b"ami"),
    ("i-bnn", *b"bnn"),
    ("i-hak", *b"hak"),
    ("i-klingon", *b"tlh"),
    ("i-lux", *b"ltz"),
    ("i-navajo", *b"nav"),
    ("i-pwn", *b"pwn"),
    ("i-tao", *b"tao"),
    ("i-tay", *b"tay"),
    ("i-tsu", *b"tsu"),
    ("no-bok", *b"nob"),
    ("no-nyn", *b"nno"),
    ("sgn-be-fr", *b"sfb"),
    ("sgn-be-nl", *b"vgt"),
    ("sgn-ch-de", *b"sgg"),
    ("zh-guoyu", *b"cmn"),
    ("zh-hakka", *b"hak"),
    ("zh-min-nan", *b"nan"),
    ("zh-xiang", *b"hsn"),
];

pub(super) fn parse_tag(bytes: &[u8]) -> Option<String> {
    let end = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
    let raw = &bytes[..end];
    if raw.is_empty()
        || raw.len() > MAX_LANGUAGE_TAG_BYTES
        || !raw.iter().all(|b| b.is_ascii_alphanumeric() || *b == b'-')
        || raw.split(|b| *b == b'-').any(|sub| sub.is_empty())
    {
        return None;
    }
    let tag = std::str::from_utf8(raw).ok()?;
    (!tag.eq_ignore_ascii_case("und")).then(|| tag.to_string())
}

pub(super) fn is_plain_iso639_2(tag: &str) -> bool {
    tag.len() == 3 && tag.bytes().all(|b| b.is_ascii_lowercase())
}

pub(super) type Iso639Code = [u8; 3];

pub(super) fn iso639_2(tag: &str) -> Option<Iso639Code> {
    if !tag.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        || tag.split('-').any(str::is_empty)
    {
        return None;
    }
    if let Some((_, code)) = GRANDFATHERED
        .iter()
        .find(|(alias, _)| tag.eq_ignore_ascii_case(alias))
    {
        return Some(*code);
    }
    let primary = tag.split('-').next()?;
    match primary.as_bytes() {
        [a, b] => {
            let key = [a.to_ascii_lowercase(), b.to_ascii_lowercase()];
            ISO_639_1
                .binary_search_by_key(&key, |(entry, _)| *entry)
                .ok()
                .map(|idx| ISO_639_1[idx].1)
        }
        [a, b, c]
            if a.is_ascii_alphabetic() && b.is_ascii_alphabetic() && c.is_ascii_alphabetic() =>
        {
            let code = [
                a.to_ascii_lowercase(),
                b.to_ascii_lowercase(),
                c.to_ascii_lowercase(),
            ];
            (&code != b"und").then_some(code)
        }
        _ => None,
    }
}
