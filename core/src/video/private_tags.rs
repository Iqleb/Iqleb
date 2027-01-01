const PRIVATE_PARTS: [&str; 10] = [
    "location",
    "gps",
    "iso6709",
    "latitude",
    "longitude",
    "altitude",
    "camera",
    "manufacturer",
    "firmware",
    "serialnumber",
];

const PRIVATE_WORDS: [&str; 10] = [
    "make", "model", "lens", "device", "serial", "geo", "loci", "xyz", "mak", "mod",
];

const DESCRIPTIVE: [&str; 16] = [
    "title",
    "displayname",
    "artist",
    "author",
    "album",
    "comment",
    "description",
    "copyright",
    "genre",
    "keywords",
    "publisher",
    "producer",
    "director",
    "performer",
    "composer",
    "year",
];

pub(crate) fn carried_tags(metadata: &[(String, String)], strip: bool) -> Vec<(String, String)> {
    metadata
        .iter()
        .filter(|(name, _)| !(strip && is_private(name)))
        .cloned()
        .collect()
}

fn is_private(name: &str) -> bool {
    let name = name.to_lowercase();
    let mut words = name.split(|part: char| !part.is_alphanumeric());
    if PRIVATE_PARTS.iter().any(|part| name.contains(part))
        || words.any(|word| PRIVATE_WORDS.contains(&word))
    {
        return true;
    }
    name.rsplit_once('.')
        .is_some_and(|(_, last)| !DESCRIPTIVE.contains(&last))
}

#[cfg(test)]
mod tests;
