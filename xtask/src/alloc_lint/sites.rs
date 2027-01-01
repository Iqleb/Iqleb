use super::bound::is_bounded;
use super::exempt::{matching, skip_ws};
use super::lexer::{is_ident, Source};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Family {
    WithCapacity,
    VecRepeat,
    Reserve,
    Resize,
    ReadExact,
    ReadToEnd,
    Repeat,
    Collect,
    Zeroed,
}

impl Family {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Family::WithCapacity => "with_capacity",
            Family::VecRepeat => "vec![x; n]",
            Family::Reserve => "reserve",
            Family::Resize => "resize",
            Family::ReadExact => "read_exact",
            Family::ReadToEnd => "read_to_end",
            Family::Repeat => "repeat",
            Family::Collect => "range collect",
            Family::Zeroed => "zeroed",
        }
    }
}

pub(super) struct Site {
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) family: Family,
    pub(super) bounded: bool,
}

fn prev_non_ws(mask: &[char], i: usize) -> Option<usize> {
    (0..i).rev().find(|&k| !mask[k].is_whitespace())
}

fn closer(open: char) -> Option<char> {
    match open {
        '(' => Some(')'),
        '[' => Some(']'),
        '{' => Some('}'),
        _ => None,
    }
}

fn split_top(mask: &[char], from: usize, to: usize, sep: char) -> Vec<(usize, usize)> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut start = from;
    for (k, &c) in mask.iter().enumerate().take(to).skip(from) {
        if closer(c).is_some() {
            depth += 1;
        } else if matches!(c, ')' | ']' | '}') {
            depth = depth.saturating_sub(1);
        } else if c == sep && depth == 0 {
            parts.push((start, k));
            start = k + 1;
        }
    }
    if mask[start..to].iter().any(|c| !c.is_whitespace()) {
        parts.push((start, to));
    }
    parts
}

fn text(chars: &[char], range: (usize, usize)) -> String {
    chars[range.0..range.1].iter().collect()
}

fn word_before(mask: &[char], i: usize) -> String {
    let Some(end) = prev_non_ws(mask, i) else {
        return String::new();
    };
    let mut start = end + 1;
    while start > 0 && is_ident(mask[start - 1]) {
        start -= 1;
    }
    mask[start..=end].iter().collect()
}

fn after_turbofish(mask: &[char], mut i: usize) -> usize {
    i = skip_ws(mask, i);
    if mask[i..].starts_with(&[':', ':', '<']) {
        let mut depth = 0;
        i += 2;
        while i < mask.len() {
            match mask[i] {
                '<' => depth += 1,
                '>' => depth -= 1,
                _ => {}
            }
            i += 1;
            if depth == 0 {
                break;
            }
        }
        i = skip_ws(mask, i);
    }
    i
}

fn is_path_call(mask: &[char], word_at: usize) -> bool {
    prev_non_ws(mask, word_at).is_some_and(|k| k > 0 && mask[k] == ':' && mask[k - 1] == ':')
}

fn is_method_call(mask: &[char], word_at: usize) -> bool {
    prev_non_ws(mask, word_at).is_some_and(|k| mask[k] == '.')
}

fn function_prefix(mask: &[char], at: usize) -> usize {
    (0..at)
        .rev()
        .find(|&k| mask[k..].starts_with(&['f', 'n', ' ']) && (k == 0 || !is_ident(mask[k - 1])))
        .unwrap_or(0)
}

fn local_rhs(mask: &[char], at: usize, name: &str) -> Option<String> {
    let from = function_prefix(mask, at);
    let region: String = mask[from..at].iter().collect();
    let needle_mut = format!("let mut {name}");
    let needle = format!("let {name}");
    let after = [needle_mut, needle]
        .iter()
        .filter_map(|n| {
            region
                .rmatch_indices(n.as_str())
                .find(|(i, _)| !region[i + n.len()..].chars().next().is_some_and(is_ident))
                .map(|(i, _)| i + n.len())
        })
        .max()?;
    let rest = &region[after..];
    let eq = rest.find('=')?;
    let rhs = rest[eq + 1..].trim_start();
    let chars: Vec<char> = rhs.chars().collect();
    let end = split_top(&chars, 0, chars.len(), ';')
        .first()
        .map_or(chars.len(), |range| range.1);
    Some(chars[..end].iter().collect())
}

fn local_is_fixed(mask: &[char], at: usize, name: &str) -> bool {
    let Some(rhs) = local_rhs(mask, at, name) else {
        return false;
    };
    if rhs.starts_with('[') {
        return true;
    }
    if rhs.starts_with("vec") {
        let chars: Vec<char> = rhs.chars().collect();
        return vec_site(&chars, &chars, 3).is_some_and(|(_, bounded, _)| bounded);
    }
    false
}

fn open_of(mask: &[char], close_at: usize) -> Option<usize> {
    let mut depth = 0usize;
    for k in (0..=close_at).rev() {
        match mask[k] {
            ')' | ']' | '}' => depth += 1,
            '(' | '[' | '{' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(k);
                }
            }
            _ => {}
        }
    }
    None
}

fn chain_start(mask: &[char], end: usize) -> usize {
    let mut i = end;
    loop {
        while let Some(k) = prev_non_ws(mask, i).filter(|&k| mask[k] == '?') {
            i = k;
        }
        let Some(k) = prev_non_ws(mask, i) else {
            return i;
        };
        if matches!(mask[k], ')' | ']' | '}') {
            let Some(open) = open_of(mask, k) else {
                return i;
            };
            i = open;
            if let Some(g) = prev_non_ws(mask, i).filter(|&g| mask[g] == '>') {
                let mut depth = 0usize;
                let mut at = g;
                loop {
                    match mask[at] {
                        '>' => depth += 1,
                        '<' => depth -= 1,
                        _ => {}
                    }
                    if depth == 0 || at == 0 {
                        break;
                    }
                    at -= 1;
                }
                i = at;
                while let Some(c) = prev_non_ws(mask, i).filter(|&c| mask[c] == ':') {
                    i = c;
                }
            }
            if let Some(b) = prev_non_ws(mask, i).filter(|&b| mask[b] == '!') {
                i = b;
            }
        }
        if let Some(k) = prev_non_ws(mask, i).filter(|&k| is_ident(mask[k])) {
            let mut start = k + 1;
            while start > 0 && is_ident(mask[start - 1]) {
                start -= 1;
            }
            i = start;
        }
        match prev_non_ws(mask, i) {
            Some(k) if mask[k] == '.' => i = k,
            Some(k) if mask[k] == ':' && k > 0 && mask[k - 1] == ':' => i = k - 1,
            _ => return i,
        }
    }
}

fn receiver(mask: &[char], method_at: usize) -> String {
    let Some(dot) = prev_non_ws(mask, method_at) else {
        return String::new();
    };
    let start = chain_start(mask, dot);
    let chain: String = mask[start..dot].iter().collect();
    let chain = chain.trim().to_string();
    let head: String = chain.chars().take_while(|&c| is_ident(c)).collect();
    let continues = chain[head.len()..].trim_start().starts_with('.') || head.len() == chain.len();
    if !head.is_empty() && continues {
        if let Some(rhs) = local_rhs(mask, method_at, &head) {
            return format!("{rhs}{}", &chain[head.len()..]);
        }
    }
    chain
}

fn read_exact_bounded(mask: &[char], at: usize, arg: &str) -> bool {
    let arg = arg.trim();
    let Some(rest) = arg.strip_prefix('&') else {
        return false;
    };
    let rest = rest.trim_start();
    let Some(rest) = rest.strip_prefix("mut") else {
        return false;
    };
    let rest = rest.trim();
    if rest.starts_with('[') {
        return true;
    }
    !rest.is_empty() && rest.chars().all(is_ident) && local_is_fixed(mask, at, rest)
}

fn call_args(mask: &[char], after_name: usize) -> Option<(Vec<(usize, usize)>, usize)> {
    let open = after_turbofish(mask, after_name);
    if mask.get(open) != Some(&'(') {
        return None;
    }
    let close = matching(mask, open)?;
    Some((split_top(mask, open + 1, close, ','), close))
}

pub(super) fn find_sites(source: &Source) -> Vec<Site> {
    let mask = &source.mask;
    let code = &source.code;
    let mut sites = Vec::new();
    let mut i = 0;
    while i < mask.len() {
        if !(is_ident(mask[i]) && (i == 0 || !is_ident(mask[i - 1]))) {
            i += 1;
            continue;
        }
        let start = i;
        while i < mask.len() && is_ident(mask[i]) {
            i += 1;
        }
        let word: String = mask[start..i].iter().collect();
        if word_before(mask, start) == "fn" {
            continue;
        }
        let method = is_method_call(mask, start);
        let found = match word.as_str() {
            "with_capacity" | "try_with_capacity" if !method => {
                call_args(mask, i).and_then(|(args, close)| {
                    let first = *args.first()?;
                    Some((Family::WithCapacity, is_bounded(&text(code, first)), close))
                })
            }
            "vec" => vec_site(mask, code, i),
            "reserve" | "reserve_exact" | "try_reserve" | "try_reserve_exact" if method => {
                call_args(mask, i).and_then(|(args, close)| {
                    (args.len() == 1)
                        .then(|| (Family::Reserve, is_bounded(&text(code, args[0])), close))
                })
            }
            "resize" | "resize_with" if method => call_args(mask, i).and_then(|(args, close)| {
                (args.len() == 2).then(|| (Family::Resize, is_bounded(&text(code, args[0])), close))
            }),
            "read_exact" if method => call_args(mask, i).and_then(|(args, close)| {
                (args.len() == 1).then(|| {
                    (
                        Family::ReadExact,
                        read_exact_bounded(mask, start, &text(code, args[0])),
                        close,
                    )
                })
            }),
            "read_to_end" | "read_to_string" if method => {
                call_args(mask, i).and_then(|(args, close)| {
                    (args.len() == 1).then(|| {
                        let chain = receiver(mask, start);
                        (Family::ReadToEnd, take_bounded(&chain), close)
                    })
                })
            }
            "repeat" if method => call_args(mask, i).and_then(|(args, close)| {
                (args.len() == 1).then(|| (Family::Repeat, is_bounded(&text(code, args[0])), close))
            }),
            "repeat_n" if !method => call_args(mask, i).and_then(|(args, close)| {
                (args.len() == 2).then(|| (Family::Repeat, is_bounded(&text(code, args[1])), close))
            }),
            "take" if method => call_args(mask, i).and_then(|(args, close)| {
                let chain = receiver(mask, start);
                (args.len() == 1 && has_word(&chain, &["repeat", "repeat_with"]))
                    .then(|| (Family::Repeat, is_bounded(&text(code, args[0])), close))
            }),
            "new_uninit_slice" | "new_zeroed_slice" | "zeroed" if is_path_call(mask, start) => {
                call_args(mask, i).and_then(|(args, close)| {
                    (args.len() == 1)
                        .then(|| (Family::Zeroed, is_bounded(&text(code, args[0])), close))
                })
            }
            _ => None,
        };
        if let Some((family, bounded, close)) = found {
            sites.push(Site {
                start,
                end: close,
                family,
                bounded,
            });
        }
    }
    range_sites(mask, code, &mut sites);
    sites.sort_by_key(|site| site.start);
    sites
}

fn top_level_range(mask: &[char], from: usize, to: usize) -> Option<(usize, usize)> {
    let mut depth = 0usize;
    let mut found = None;
    let mut k = from;
    while k < to {
        match mask[k] {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => return None,
            '.' if depth == 0 && mask.get(k + 1) == Some(&'.') => {
                if k == from || mask[k - 1] == '.' || mask.get(k + 2) == Some(&'.') {
                    return None;
                }
                if found.is_some() {
                    return None;
                }
                let upper = if mask.get(k + 2) == Some(&'=') {
                    k + 3
                } else {
                    k + 2
                };
                found = Some((k, upper));
                k = upper;
                continue;
            }
            _ => {}
        }
        k += 1;
    }
    found.filter(|&(_, upper)| mask[upper..to].iter().any(|c| !c.is_whitespace()))
}

fn chain_collects(mask: &[char], close: usize) -> bool {
    let mut at = close + 1;
    loop {
        at = skip_ws(mask, at);
        match mask.get(at) {
            Some('?') => at += 1,
            Some('.') => {
                at = skip_ws(mask, at + 1);
                let start = at;
                while at < mask.len() && is_ident(mask[at]) {
                    at += 1;
                }
                let name: String = mask[start..at].iter().collect();
                if matches!(name.as_str(), "collect" | "unzip" | "collect_into") {
                    return true;
                }
                let open = after_turbofish(mask, at);
                if mask.get(open) == Some(&'(') {
                    match matching(mask, open) {
                        Some(end) => at = end + 1,
                        None => return false,
                    }
                } else {
                    at = open;
                }
            }
            _ => return false,
        }
    }
}

fn inside_collecting_call(mask: &[char], open: usize) -> bool {
    let mut depth = 0usize;
    for k in (0..open).rev() {
        match mask[k] {
            ')' | ']' | '}' => depth += 1,
            '(' | '[' | '{' => {
                if depth == 0 {
                    return mask[k] == '('
                        && matches!(word_before(mask, k).as_str(), "extend" | "from_iter");
                }
                depth -= 1;
            }
            _ => {}
        }
    }
    false
}

fn range_sites(mask: &[char], code: &[char], sites: &mut Vec<Site>) {
    for open in 0..mask.len() {
        if mask[open] != '(' {
            continue;
        }
        let Some(close) = matching(mask, open) else {
            continue;
        };
        let Some((_, upper)) = top_level_range(mask, open + 1, close) else {
            continue;
        };
        let counted = match word_before(mask, open).as_str() {
            "from_iter" | "extend" => true,
            "" | "in" | "return" | "else" | "match" | "if" | "while" | "mut" => {
                chain_collects(mask, close) || inside_collecting_call(mask, open)
            }
            _ => false,
        };
        if counted {
            sites.push(Site {
                start: open,
                end: close,
                family: Family::Collect,
                bounded: is_bounded(&text(code, (upper, close))),
            });
        }
    }
}

fn vec_site(mask: &[char], code: &[char], after_word: usize) -> Option<(Family, bool, usize)> {
    let bang = skip_ws(mask, after_word);
    if mask.get(bang) != Some(&'!') {
        return None;
    }
    let open = skip_ws(mask, bang + 1);
    closer(*mask.get(open)?)?;
    let close = matching(mask, open)?;
    let parts = split_top(mask, open + 1, close, ';');
    (parts.len() == 2).then(|| (Family::VecRepeat, is_bounded(&text(code, parts[1])), close))
}

fn has_word(prefix: &str, words: &[&str]) -> bool {
    prefix
        .split(|c: char| !is_ident(c))
        .any(|w| words.contains(&w))
}

fn take_bounded(prefix: &str) -> bool {
    let chars: Vec<char> = prefix.chars().collect();
    let mut i = 0;
    while i + 5 <= chars.len() {
        if chars[i..].starts_with(&['t', 'a', 'k', 'e']) && (i == 0 || !is_ident(chars[i - 1])) {
            let open = skip_ws(&chars, i + 4);
            if chars.get(open) == Some(&'(') {
                if let Some(close) = matching(&chars, open) {
                    let arg: String = chars[open + 1..close].iter().collect();
                    if is_bounded(&arg) {
                        return true;
                    }
                }
            }
        }
        i += 1;
    }
    false
}
