use std::collections::BTreeMap;

use super::allowlist::entry_of;
use super::Found;

pub(super) struct Moved {
    pub(super) from: String,
    pub(super) to: String,
    pub(super) snippet: String,
}

pub(super) fn pair_moves(entries: &[(&str, &str)], sites: &[(&str, &str)]) -> Vec<(usize, String)> {
    let mut moves = Vec::new();
    for (index, &(path, snippet)) in entries.iter().enumerate() {
        let shared = entries.iter().filter(|e| e.1 == snippet).count();
        let mut moved = sites.iter().filter(|s| s.1 == snippet && s.0 != path);
        if let (1, Some(site), None) = (shared, moved.next(), moved.next()) {
            moves.push((index, site.0.to_string()));
        }
    }
    moves
}

pub(super) fn rewrite_moves(found: &[Found], text: &str) -> (String, Vec<Moved>) {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let mut site_left: BTreeMap<String, usize> = BTreeMap::new();
    for site in found {
        *site_left
            .entry(super::allowlist::key(&site.path, &site.snippet))
            .or_default() += 1;
    }
    let mut unmatched = Vec::new();
    for (number, line) in lines.iter().enumerate() {
        let Some((entry, _)) = entry_of(line) else {
            continue;
        };
        match site_left.get_mut(entry) {
            Some(count) if *count > 0 => *count -= 1,
            _ => unmatched.push((number, entry.split_once(':').unwrap_or((entry, "")))),
        }
    }
    let mut unmatched_sites = Vec::new();
    for site in found {
        let count = site_left.get_mut(&super::allowlist::key(&site.path, &site.snippet));
        if let Some(count) = count.filter(|count| **count > 0) {
            *count -= 1;
            unmatched_sites.push((site.path.as_str(), site.snippet.as_str()));
        }
    }
    let entries: Vec<(&str, &str)> = unmatched.iter().map(|&(_, parts)| parts).collect();
    let mut rewritten: Vec<String> = lines.iter().map(|line| line.to_string()).collect();
    let mut moved = Vec::new();
    for (index, to) in pair_moves(&entries, &unmatched_sites) {
        let (number, (from, snippet)) = unmatched[index];
        rewritten[number] = format!("{to}{}", &lines[number][from.len()..]);
        moved.push(Moved {
            from: from.to_string(),
            to,
            snippet: snippet.to_string(),
        });
    }
    (rewritten.concat(), moved)
}
