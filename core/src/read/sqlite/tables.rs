use rusqlite::Connection;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use super::connection::connect;
use super::errors::{damaged_schema, read_error};
use crate::format::SheetSelector;
use crate::read::dimensions::group_digits;
use crate::read::geodata::geopackage::Listed;
use crate::read::text_parallel::{stamp, FileStamp};
use crate::read::xpt::layout::Member;
use crate::{Detail, IqlebError, Ours};

pub(super) const MAX_SCHEMA_OBJECTS: u64 = 60_000;

const OBJECT_UNITS: u64 = 4;

const MAX_SCHEMA_ROWS: u64 = 150_000;

const IMPLICIT_INDEX_PREFIX: &str = "sqlite_autoindex_";

const FTS3_SHADOWS: &[&str] = &["content", "docsize", "segdir", "segments", "stat"];

const FTS5_SHADOWS: &[&str] = &["config", "content", "data", "docsize", "idx"];

const RTREE_SHADOWS: &[&str] = &["node", "parent", "rowid"];

const SCHEMA_LOAD_OPS_PER_ROW: u64 = 9;

const SCHEMA_LOAD_BUDGET: Duration = Duration::from_secs(30);

const SCHEMA_LOAD_TICK: std::os::raw::c_int = 1_000;

const SCHEMA_ROWS: &str = "SELECT type, name, sql FROM sqlite_master";

pub(crate) fn table_names(path: &Path) -> Result<Vec<String>, IqlebError> {
    let mut conn = connect(path)?;
    tables(&mut conn, path).map(|tables| tables.available)
}

#[doc(hidden)]
pub fn table_names_within(path: &Path, budget: Duration) -> Result<Vec<String>, IqlebError> {
    let mut conn = connect(path)?;
    tables_within(&mut conn, path, budget).map(|tables| tables.available)
}

pub(crate) fn unavailable_tables(path: &Path) -> Vec<(String, String)> {
    connect(path)
        .and_then(|mut conn| tables(&mut conn, path))
        .map(|tables| tables.unavailable)
        .unwrap_or_default()
}

#[derive(Default)]
pub(super) struct Shared {
    tables: Mutex<Option<Arc<Tables>>>,
    idle: Mutex<Vec<Connection>>,
    catalog: Mutex<Option<Arc<Listed>>>,
    members: Mutex<Option<(FileStamp, Arc<Vec<Member>>)>>,
}

struct Run {
    paths: BTreeSet<PathBuf>,
    held: Mutex<Vec<(PathBuf, Arc<Shared>)>>,
}

impl Run {
    fn shared(&self, path: &Path) -> Arc<Shared> {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        let shared = match held.iter().position(|(shared, _)| shared == path) {
            Some(at) => held.remove(at).1,
            None => Arc::default(),
        };
        if held.len() == MAX_SHARED_DATABASES {
            held.remove(0);
        }
        held.push((path.to_path_buf(), Arc::clone(&shared)));
        shared
    }
}

static RUNS: Mutex<Vec<Arc<Run>>> = Mutex::new(Vec::new());

const MAX_SHARED_DATABASES: usize = 64;

pub struct SharedSqlite(Arc<Run>);

pub fn share_sqlite(paths: &[PathBuf]) -> SharedSqlite {
    let mut runs = RUNS.lock().unwrap_or_else(PoisonError::into_inner);
    let run = Arc::new(Run {
        paths: paths
            .iter()
            .filter(|path| runs.iter().all(|run| !run.paths.contains(*path)))
            .cloned()
            .collect(),
        held: Mutex::default(),
    });
    runs.push(Arc::clone(&run));
    SharedSqlite(run)
}

impl Drop for SharedSqlite {
    fn drop(&mut self) {
        RUNS.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|run| !Arc::ptr_eq(run, &self.0));
    }
}

#[doc(hidden)]
pub fn sqlite_is_shared(path: &Path) -> bool {
    run_of(path).is_some()
}

fn run_of(path: &Path) -> Option<Arc<Run>> {
    RUNS.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .find(|run| run.paths.contains(path))
        .cloned()
}

pub(super) fn shared_for(path: &Path) -> Option<Arc<Shared>> {
    run_of(path).map(|run| run.shared(path))
}

pub(crate) fn shared_catalog(
    path: &Path,
    read: impl FnOnce() -> Result<Listed, IqlebError>,
) -> Result<Arc<Listed>, IqlebError> {
    let Some(shared) = shared_for(path) else {
        return read().map(Arc::new);
    };
    let mut cached = shared
        .catalog
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    if let Some(listed) = &*cached {
        return Ok(Arc::clone(listed));
    }
    let listed = Arc::new(read()?);
    *cached = Some(Arc::clone(&listed));
    Ok(listed)
}

pub(crate) fn shared_members(
    path: &Path,
    read: impl FnOnce() -> Result<Vec<Member>, IqlebError>,
) -> Result<Arc<Vec<Member>>, IqlebError> {
    let Some(shared) = shared_for(path) else {
        return read().map(Arc::new);
    };
    let current = stamp(path)?;
    let mut cached = shared
        .members
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    if let Some((listed, members)) = &*cached {
        if *listed == current {
            return Ok(Arc::clone(members));
        }
    }
    let members = Arc::new(read()?);
    *cached = Some((current, Arc::clone(&members)));
    Ok(members)
}

impl Shared {
    pub(super) fn tables(
        &self,
        conn: &mut Connection,
        path: &Path,
    ) -> Result<Arc<Tables>, IqlebError> {
        let mut cached = self.tables.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(tables) = &*cached {
            return Ok(Arc::clone(tables));
        }
        let tables = Arc::new(tables(conn, path)?);
        *cached = Some(Arc::clone(&tables));
        Ok(tables)
    }

    pub(super) fn take(&self) -> Option<Connection> {
        self.idle
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop()
    }

    pub(super) fn give_back(&self, conn: Connection) {
        if conn.is_autocommit() || conn.execute_batch("ROLLBACK").is_ok() {
            self.idle
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(conn);
        }
    }
}

pub(super) struct Tables {
    pub(super) available: Vec<String>,
    pub(super) unavailable: Vec<(String, String)>,
    by_name: HashMap<String, Listing>,
}

#[derive(Clone, Copy)]
pub(super) enum Listing {
    Available(usize),
    Unavailable(usize),
    Hidden,
}

impl Tables {
    pub(super) fn find(&self, name: &str) -> Option<Listing> {
        count_choice_step();
        self.by_name.get(&name.to_ascii_lowercase()).copied()
    }
}

#[cfg(test)]
std::thread_local! {
    pub(super) static CHOICE_STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn count_choice_step() {
    #[cfg(test)]
    CHOICE_STEPS.with(|steps| steps.set(steps.get() + 1));
}

#[cfg(test)]
pub(super) static LISTINGS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

pub(super) fn tables(conn: &mut Connection, path: &Path) -> Result<Tables, IqlebError> {
    tables_within(conn, path, SCHEMA_LOAD_BUDGET)
}

pub(super) fn tables_within(
    conn: &mut Connection,
    path: &Path,
    budget: Duration,
) -> Result<Tables, IqlebError> {
    #[cfg(test)]
    LISTINGS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .extend(conn.path().map(PathBuf::from));
    check_schema_size(conn, path, budget)?;
    let entries = schema_entries(conn).map_err(|e| read_error(path, e))?;
    let mut shadows = ShadowTables::default();
    for entry in &entries {
        if let Some(module) = &entry.module {
            shadows.register(&entry.name, module);
        }
    }
    let mut tables = Tables {
        available: Vec::new(),
        unavailable: Vec::new(),
        by_name: HashMap::new(),
    };
    for entry in entries {
        let key = entry.name.to_ascii_lowercase();
        let shadow = entry.module.is_none() && shadows.contains(&entry.name);
        let listing = if entry.is_internal || shadow {
            Listing::Hidden
        } else if let Some(module) = entry
            .module
            .is_some()
            .then(|| missing_module(conn, &entry.name))
            .flatten()
        {
            tables.unavailable.push((entry.name, module));
            Listing::Unavailable(tables.unavailable.len() - 1)
        } else {
            tables.available.push(entry.name);
            Listing::Available(tables.available.len() - 1)
        };
        tables.by_name.insert(key, listing);
    }
    Ok(tables)
}

struct SchemaEntry {
    name: String,
    module: Option<String>,
    is_internal: bool,
}

fn schema_entries(conn: &Connection) -> rusqlite::Result<Vec<SchemaEntry>> {
    let mut stmt = conn.prepare(
        "SELECT name, \
         sql, \
         name LIKE 'sqlite\\_%' ESCAPE '\\' FROM sqlite_master \
         WHERE type = 'table'",
    )?;
    let entries = stmt
        .query_map([], |row| {
            Ok(SchemaEntry {
                name: row.get(0)?,
                module: row
                    .get::<_, Option<String>>(1)?
                    .and_then(|sql| module_of(&sql)),
                is_internal: row.get(2)?,
            })
        })?
        .collect();
    entries
}

#[derive(Default)]
pub(in crate::read) struct ShadowTables(HashMap<String, &'static [&'static str]>);

impl ShadowTables {
    pub(in crate::read) fn register(&mut self, name: &str, module: &str) {
        let suffixes = match module.to_ascii_lowercase().as_str() {
            "fts3" | "fts4" => FTS3_SHADOWS,
            "fts5" => FTS5_SHADOWS,
            "rtree" | "rtree_i32" => RTREE_SHADOWS,
            _ => return,
        };
        self.0.insert(name.to_ascii_lowercase(), suffixes);
    }

    pub(in crate::read) fn contains(&self, name: &str) -> bool {
        name.rsplit_once('_').is_some_and(|(owner, suffix)| {
            self.0
                .get(&owner.to_ascii_lowercase())
                .is_some_and(|suffixes| suffixes.iter().any(|s| s.eq_ignore_ascii_case(suffix)))
        })
    }
}

pub(in crate::read) fn module_of(sql: &str) -> Option<String> {
    let mut rest = sql;
    for keyword in ["create", "virtual", "table"] {
        let (found, tail) = word(rest)?;
        if !found.eq_ignore_ascii_case(keyword) {
            return None;
        }
        rest = tail;
    }
    rest = if_not_exists(rest).unwrap_or(rest);
    let module = word(rest)
        .and_then(|(_, rest)| word(rest))
        .and_then(|(using, rest)| {
            using
                .eq_ignore_ascii_case("using")
                .then(|| word(rest).map(|(module, _)| module))?
        });
    Some(module.unwrap_or_default())
}

fn if_not_exists(text: &str) -> Option<&str> {
    let mut rest = text;
    for keyword in ["if", "not", "exists"] {
        let (found, tail) = word(rest)?;
        found.eq_ignore_ascii_case(keyword).then_some(())?;
        rest = tail;
    }
    Some(rest)
}

fn skip_blank(mut text: &str) -> &str {
    loop {
        text = text.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
        if let Some(rest) = text.strip_prefix("--") {
            text = rest.split_once('\n').map_or("", |(_, tail)| tail);
        } else if let Some(rest) = text.strip_prefix("/*") {
            text = rest.split_once("*/").map_or("", |(_, tail)| tail);
        } else {
            return text;
        }
    }
}

fn word(text: &str) -> Option<(String, &str)> {
    let text = skip_blank(text);
    let first = text.chars().next()?;
    let close = match first {
        '"' | '\'' | '`' => first,
        '[' => ']',
        _ => {
            let end = text
                .find(|c: char| {
                    !(c.is_ascii_alphanumeric() || c == '_' || c == '$' || !c.is_ascii())
                })
                .unwrap_or(text.len());
            return (end > 0).then(|| (text[..end].to_string(), &text[end..]));
        }
    };
    let mut word = String::new();
    let mut rest = &text[first.len_utf8()..];
    loop {
        let (chunk, tail) = rest.split_once(close)?;
        word.push_str(chunk);
        match tail.strip_prefix(close) {
            Some(after) => {
                word.push(close);
                rest = after;
            }
            _ => return Some((word, tail)),
        }
    }
}

fn check_schema_size(
    conn: &mut Connection,
    path: &Path,
    budget: Duration,
) -> Result<(), IqlebError> {
    let tripped = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&tripped);
    let slow = Arc::new(AtomicBool::new(false));
    let late = Arc::clone(&slow);
    let started = Instant::now();
    let mut ops = 0u64;
    conn.progress_handler(
        SCHEMA_LOAD_TICK,
        Some(move || {
            ops += SCHEMA_LOAD_TICK as u64;
            let over = ops > SCHEMA_LOAD_OPS_PER_ROW * MAX_SCHEMA_ROWS;
            let overdue = started.elapsed() > budget;
            flag.store(over, Ordering::Relaxed);
            late.store(overdue, Ordering::Relaxed);
            over || overdue
        }),
    )
    .map_err(|e| read_error(path, e))?;
    let loaded = conn.prepare(SCHEMA_ROWS).map(drop);
    let _ = conn.progress_handler(0, None::<fn() -> bool>);
    let prepared = loaded.and_then(|()| conn.prepare(SCHEMA_ROWS));
    let rows = group_digits(MAX_SCHEMA_ROWS);
    let too_many_rows = || {
        refusal(
            path,
            format!(
                "its schema has more than {rows} entries (implicit indexes included), and Iqleb reads at most {rows}"
            ),
        )
    };
    let mut stmt = match prepared {
        Ok(stmt) => stmt,
        Err(_) if slow.load(Ordering::Relaxed) => {
            return Err(refusal(
                path,
                format!(
                    "loading its schema takes more than {} seconds, and Iqleb gives up after that",
                    budget.as_secs()
                ),
            ))
        }
        Err(_) if tripped.load(Ordering::Relaxed) => return Err(too_many_rows()),
        Err(e) => return Err(read_error(path, e)),
    };
    let fail = |e| match e {
        rusqlite::Error::InvalidColumnType(..) => damaged_schema(path),
        _ => read_error(path, e),
    };
    let (mut count, mut units) = (0u64, 0u64);
    let mut entries = stmt.query([]).map_err(fail)?;
    while let Some(row) = entries.next().map_err(fail)? {
        count += 1;
        if count > MAX_SCHEMA_ROWS {
            return Err(too_many_rows());
        }
        let sql = row.get::<_, Option<String>>(2).map_err(fail)?;
        units += object_units(
            &row.get::<_, String>(0).map_err(fail)?,
            &row.get::<_, String>(1).map_err(fail)?,
            sql.as_deref(),
        );
    }
    if units <= MAX_SCHEMA_OBJECTS * OBJECT_UNITS {
        return Ok(());
    }
    Err(refusal(
        path,
        format!(
            "its schema counts as {} schema objects (a table, view or trigger is one, an index or a virtual table is three), and Iqleb reads at most {}",
            group_digits(units.div_ceil(OBJECT_UNITS)),
            group_digits(MAX_SCHEMA_OBJECTS)
        ),
    ))
}

fn object_units(kind: &str, name: &str, sql: Option<&str>) -> u64 {
    match kind {
        "index" if is_implicit_index(name) => 1,
        "index" => 3 * OBJECT_UNITS,
        "table" if sql.and_then(module_of).is_some() => 3 * OBJECT_UNITS,
        _ => OBJECT_UNITS,
    }
}

fn is_implicit_index(name: &str) -> bool {
    name.as_bytes()
        .get(..IMPLICIT_INDEX_PREFIX.len())
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(IMPLICIT_INDEX_PREFIX.as_bytes()))
}

fn refusal(path: &Path, reason: String) -> IqlebError {
    IqlebError::ReadFailed {
        path: path.display().to_string(),
        detail: Detail::ours(Ours::SqliteSchemaTooLarge { message: reason }),
    }
}

pub(super) fn is_view(conn: &Connection, name: &str) -> bool {
    conn.query_row(
        "SELECT 1 FROM sqlite_master WHERE type = 'view' AND lower(name) = lower(?)",
        [name],
        |_| Ok(()),
    )
    .is_ok()
}

pub(super) fn missing_module(conn: &Connection, table: &str) -> Option<String> {
    match conn.prepare(&format!("SELECT 1 FROM {} LIMIT 0", quote_ident(table))) {
        Err(rusqlite::Error::SqliteFailure(_, Some(message))) => {
            message.strip_prefix("no such module: ").map(str::to_string)
        }
        _ => None,
    }
}

fn column_info(conn: &Connection, table: &str, field: &str) -> rusqlite::Result<Vec<String>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {field} FROM pragma_table_xinfo(?) WHERE hidden != 1 ORDER BY cid"
    ))?;
    let values = stmt
        .query_map([table], |row| row.get::<_, String>(0))?
        .collect();
    values
}

pub(super) fn columns(conn: &Connection, table: &str) -> rusqlite::Result<Vec<String>> {
    column_info(conn, table, "name")
}

pub(super) fn declared_types(conn: &Connection, table: &str) -> rusqlite::Result<Vec<String>> {
    column_info(conn, table, "type")
}

pub(crate) fn resolve_table(
    names: &[String],
    selector: Option<&SheetSelector>,
) -> Result<String, IqlebError> {
    match selector {
        None | Some(SheetSelector::All) => names
            .first()
            .cloned()
            .ok_or(IqlebError::TableIndexOutOfRange { index: 0, count: 0 }),
        Some(SheetSelector::Index(i)) => {
            let digits = i.to_string();
            names
                .iter()
                .find(|n| **n == digits)
                .or_else(|| names.get(*i))
                .cloned()
                .ok_or(IqlebError::TableIndexOutOfRange {
                    index: *i,
                    count: names.len(),
                })
        }
        Some(SheetSelector::Numeric { text, index }) => names
            .iter()
            .find(|n| *n == text)
            .or_else(|| names.get(*index))
            .cloned()
            .ok_or(IqlebError::TableIndexOutOfRange {
                index: *index,
                count: names.len(),
            }),
        Some(SheetSelector::Name(name)) => names
            .iter()
            .find(|n| {
                count_choice_step();
                *n == name
            })
            .or_else(|| {
                names.iter().find(|n| {
                    count_choice_step();
                    n.eq_ignore_ascii_case(name)
                })
            })
            .cloned()
            .ok_or_else(|| table_not_found(names, name)),
    }
}

pub(super) fn table_not_found(names: &[String], name: &str) -> IqlebError {
    IqlebError::TableNotFound {
        name: name.to_owned(),
        available: crate::inspect::available_names(
            names.iter().map(String::as_str),
            "--list-tables",
        ),
    }
}

pub(super) fn quote_ident(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}
