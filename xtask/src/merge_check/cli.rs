pub(super) fn parse_args(
    args: &[String],
) -> Result<(String, String, bool, Option<String>), String> {
    let mut head = None;
    let mut pr_body = None;
    let mut base = "main".to_string();
    let mut tests = false;
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--base" => {
                base = valid_ref(iter.next().ok_or("--base needs a branch name")?)?;
            }
            "--tests" => tests = true,
            "--pr-body" => pr_body = Some(body_file(iter.next())?),
            flag if flag.starts_with('-') => return Err(format!("unknown flag '{flag}'")),
            _ if head.is_some() => return Err("only one <pr-ref> is accepted".to_string()),
            _ => head = Some(valid_ref(arg)?),
        }
    }
    Ok((
        head.unwrap_or_else(|| "HEAD".to_string()),
        base,
        tests,
        pr_body,
    ))
}

pub(super) fn body_file(value: Option<&String>) -> Result<String, String> {
    match value {
        Some(file) if !file.is_empty() && !file.starts_with('-') => Ok(file.clone()),
        _ => Err("--pr-body needs a file".to_string()),
    }
}

pub(super) fn valid_ref(name: &str) -> Result<String, String> {
    if name.is_empty() || name.starts_with('-') || name.contains("..") {
        Err(format!("invalid ref '{name}'"))
    } else {
        Ok(name.to_string())
    }
}

pub(super) const MIN_TREE_DIGITS: usize = 7;
pub(super) const MAX_TREE_DIGITS: usize = 64;

#[derive(Debug, PartialEq, Eq)]
pub(super) struct BatchArgs {
    pub(super) heads: Vec<String>,
    pub(super) base: String,
    pub(super) tests: bool,
    pub(super) full: bool,
    pub(super) bisect: bool,
    pub(super) pr_bodies: Vec<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Invocation {
    Single {
        head: String,
        base: String,
        tests: bool,
        pr_body: Option<String>,
    },
    Batch(BatchArgs),
    ExpectTree {
        tree: String,
        base: String,
    },
}

pub(super) fn parse_command(args: &[String]) -> Result<Invocation, String> {
    let has = |flag: &str| args.iter().any(|arg| arg == flag);
    if has("--batch") {
        return parse_batch(args).map(Invocation::Batch);
    }
    if has("--expect-tree") {
        return parse_expect_tree(args);
    }
    let (head, base, tests, pr_body) = parse_args(args)?;
    Ok(Invocation::Single {
        head,
        base,
        tests,
        pr_body,
    })
}

pub(super) fn parse_batch(args: &[String]) -> Result<BatchArgs, String> {
    let mut parsed = BatchArgs {
        heads: Vec::new(),
        base: "main".to_string(),
        tests: false,
        full: false,
        bisect: false,
        pr_bodies: Vec::new(),
    };
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--batch" => {}
            "--base" => {
                parsed.base = valid_ref(iter.next().ok_or("--base needs a branch name")?)?;
            }
            "--tests" => parsed.tests = true,
            "--full" => parsed.full = true,
            "--bisect" => parsed.bisect = true,
            "--pr-body" => parsed.pr_bodies.push(body_file(iter.next())?),
            "--expect-tree" => return Err("--expect-tree cannot be combined with --batch".into()),
            flag if flag.starts_with('-') => return Err(format!("unknown flag '{flag}'")),
            _ => parsed.heads.push(valid_ref(arg)?),
        }
    }
    if parsed.full && parsed.tests {
        return Err("--full and --tests cannot be combined".to_string());
    }
    if parsed.heads.is_empty() {
        return Err("--batch needs at least one <pr-head-sha>".to_string());
    }
    if !parsed.pr_bodies.is_empty() && parsed.pr_bodies.len() != parsed.heads.len() {
        return Err(format!(
            "--pr-body needs one file per head: {} heads, {} bodies",
            parsed.heads.len(),
            parsed.pr_bodies.len()
        ));
    }
    Ok(parsed)
}

pub(super) fn parse_expect_tree(args: &[String]) -> Result<Invocation, String> {
    let mut tree = None;
    let mut base = "main".to_string();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--expect-tree" => tree = Some(valid_tree(iter.next())?),
            "--base" => {
                base = valid_ref(iter.next().ok_or("--base needs a branch name")?)?;
            }
            other => return Err(format!("--expect-tree does not accept '{other}'")),
        }
    }
    let tree = tree.ok_or("--expect-tree needs a tree sha")?;
    Ok(Invocation::ExpectTree { tree, base })
}

pub(super) fn valid_tree(value: Option<&String>) -> Result<String, String> {
    let tree = value.ok_or("--expect-tree needs a tree sha")?;
    let digits = (MIN_TREE_DIGITS..=MAX_TREE_DIGITS).contains(&tree.len());
    if digits && tree.chars().all(|c| c.is_ascii_hexdigit()) {
        Ok(tree.to_ascii_lowercase())
    } else {
        Err(format!(
            "invalid tree sha '{tree}': need {MIN_TREE_DIGITS} to {MAX_TREE_DIGITS} hex digits"
        ))
    }
}
