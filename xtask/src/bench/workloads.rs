use std::path::{Path, PathBuf};

use super::tools::{stdout_of, Tool};

const MILLER_BOOLEAN: &str = "$active = boolean($active)";
const DUCKDB_OFFLINE: &str = "SET autoinstall_known_extensions=false; ";

pub(super) struct Workload {
    pub(super) id: &'static str,
    pub(super) fixture: &'static str,
    pub(super) to: &'static str,
    pub(super) codec: Option<&'static str>,
    pub(super) rivals: &'static [&'static str],
}

const fn workload(
    id: &'static str,
    fixture: &'static str,
    to: &'static str,
    codec: Option<&'static str>,
    rivals: &'static [&'static str],
) -> Workload {
    Workload {
        id,
        fixture,
        to,
        codec,
        rivals,
    }
}

pub(super) const SNAPPY: Option<&str> = Some("snappy");
const QUERY: &[&str] = &["duckdb", "polars", "pandas_pyarrow"];
const FRAMES: &[&str] = &["polars", "pandas_pyarrow"];

pub(super) const TABULAR: [Workload; 17] = [
    workload(
        "csv_to_parquet_snappy",
        "csv_mixed",
        "parquet",
        SNAPPY,
        QUERY,
    ),
    workload(
        "csv_to_parquet_zstd3",
        "csv_mixed",
        "parquet",
        Some("zstd:3"),
        QUERY,
    ),
    workload(
        "csv_to_parquet_zstd_bare",
        "csv_mixed",
        "parquet",
        Some("zstd"),
        &[],
    ),
    workload(
        "csv_gz_to_parquet_snappy",
        "csv_mixed_gz",
        "parquet",
        SNAPPY,
        QUERY,
    ),
    workload(
        "jsonl_zst_to_parquet_snappy",
        "jsonl_mixed_zst",
        "parquet",
        SNAPPY,
        QUERY,
    ),
    workload(
        "json_to_parquet_snappy",
        "json_array",
        "parquet",
        SNAPPY,
        QUERY,
    ),
    workload(
        "jsonl_to_parquet_snappy",
        "jsonl_mixed",
        "parquet",
        SNAPPY,
        QUERY,
    ),
    workload(
        "xlsx_to_parquet_snappy",
        "xlsx_shared_strings",
        "parquet",
        SNAPPY,
        &["python_calamine", "python_openpyxl"],
    ),
    workload(
        "xlsx_to_csv",
        "xlsx_shared_strings",
        "csv",
        None,
        &["libreoffice", "python_calamine", "python_openpyxl"],
    ),
    workload(
        "sqlite_all_to_parquet_snappy",
        "sqlite_multitable",
        "parquet",
        SNAPPY,
        &["duckdb"],
    ),
    workload(
        "parquet_snappy_to_csv",
        "parquet_snappy",
        "csv",
        None,
        QUERY,
    ),
    workload(
        "parquet_zstd_to_jsonl",
        "parquet_zstd",
        "jsonl",
        None,
        QUERY,
    ),
    workload("parquet_to_arrow", "parquet_snappy", "arrow", None, FRAMES),
    workload(
        "arrow_to_parquet_snappy",
        "arrow_ipc",
        "parquet",
        SNAPPY,
        FRAMES,
    ),
    workload(
        "csv_to_jsonl",
        "csv_mixed",
        "jsonl",
        None,
        &["duckdb", "polars", "qsv", "miller"],
    ),
    workload(
        "avro_to_parquet_snappy",
        "avro_mixed",
        "parquet",
        SNAPPY,
        FRAMES,
    ),
    workload(
        "orc_to_parquet_snappy",
        "orc_mixed",
        "parquet",
        SNAPPY,
        FRAMES,
    ),
];

pub(super) struct Job<'a> {
    pub(super) workload: &'a Workload,
    pub(super) format: &'a str,
    pub(super) input: &'a Path,
    pub(super) tables: &'a [String],
    pub(super) single: bool,
}

pub(super) struct Invocation {
    pub(super) argv: Vec<String>,
    pub(super) env: Vec<(&'static str, &'static str)>,
    pub(super) stdout: Option<PathBuf>,
}

fn strings(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|part| (*part).to_owned()).collect()
}

fn quoted(path: &Path) -> String {
    format!("'{}'", path.display().to_string().replace('\'', "''"))
}

fn iqleb(job: &Job, input: &str, out: &str, dir: &str) -> Vec<String> {
    let mut args = if job.tables.is_empty() {
        strings(&["convert", input, "-o", out])
    } else {
        strings(&[
            "convert",
            input,
            "--to",
            job.workload.to,
            "--table",
            "all",
            "--output-dir",
            dir,
        ])
    };
    if let Some(codec) = job.workload.codec {
        args.extend(strings(&["--codec", codec]));
    }
    if job.single {
        args.extend(strings(&["-j", "1"]));
    }
    args.push("--json".into());
    args
}

fn duckdb(job: &Job, out: &Path, dir: &Path) -> Vec<String> {
    let input = quoted(job.input);
    let shape = match (job.workload.to, job.workload.codec) {
        ("parquet", Some("zstd:3")) => "FORMAT parquet, COMPRESSION zstd, COMPRESSION_LEVEL 3",
        ("parquet", _) => "FORMAT parquet, COMPRESSION snappy",
        ("jsonl", _) => "FORMAT json",
        _ => "FORMAT csv, HEADER",
    };
    let mut sql = DUCKDB_OFFLINE.to_owned();
    if job.single {
        sql.push_str("PRAGMA threads=1; ");
    }
    if job.tables.is_empty() {
        let reader = match job.format {
            "csv" | "csv.gz" => "read_csv",
            "parquet" => "read_parquet",
            _ => "read_json",
        };
        sql.push_str(&format!(
            "COPY (FROM {reader}({input})) TO {} ({shape});",
            quoted(out)
        ));
    } else {
        sql.push_str(&format!(
            "LOAD sqlite; ATTACH {input} AS source (TYPE sqlite, READ_ONLY);"
        ));
        for table in job.tables {
            let file = quoted(&dir.join(format!("{table}.parquet")));
            sql.push_str(&format!(" COPY source.{table} TO {file} ({shape});"));
        }
    }
    vec!["-c".into(), sql]
}

fn polars(job: &Job) -> String {
    let read = match job.format {
        "csv" | "csv.gz" => "read_csv",
        "json" => "read_json",
        "parquet" => "read_parquet",
        "arrow" => "read_ipc",
        _ => "read_ndjson",
    };
    let write = match (job.workload.to, job.workload.codec) {
        ("parquet", Some("zstd:3")) => {
            "write_parquet(sys.argv[2], compression='zstd', compression_level=3)"
        }
        ("parquet", _) => "write_parquet(sys.argv[2], compression='snappy')",
        ("csv", _) => "write_csv(sys.argv[2])",
        ("arrow", _) => "write_ipc(sys.argv[2])",
        _ => "write_ndjson(sys.argv[2])",
    };
    format!("import sys, polars\npolars.{read}(sys.argv[1]).{write}")
}

const PYARROW_SINGLE: &str =
    "import pyarrow\npyarrow.set_cpu_count(1)\npyarrow.set_io_thread_count(1)\n";

fn pyarrow_parquet(codec: Option<&str>) -> &'static str {
    if codec == Some("zstd:3") {
        "import pyarrow.parquet\npyarrow.parquet.write_table(table, sys.argv[2], compression='zstd', compression_level=3)"
    } else {
        "import pyarrow.parquet\npyarrow.parquet.write_table(table, sys.argv[2], compression='snappy')"
    }
}

fn pandas_pyarrow(job: &Job) -> String {
    let read = match job.format {
        "csv" | "csv.gz" => "import pyarrow.csv\ntable = pyarrow.csv.read_csv(sys.argv[1])",
        "json" => "import pandas\ntable = pyarrow.Table.from_pandas(pandas.read_json(sys.argv[1]), preserve_index=False)",
        "parquet" => "import pyarrow.parquet\ntable = pyarrow.parquet.read_table(sys.argv[1])",
        "arrow" => "import pyarrow.ipc\ntable = pyarrow.ipc.open_file(pyarrow.memory_map(sys.argv[1])).read_all()",
        _ => "import pyarrow.json\ntable = pyarrow.json.read_json(pyarrow.input_stream(sys.argv[1]))",
    };
    let write = match job.workload.to {
        "parquet" => pyarrow_parquet(job.workload.codec),
        "csv" => "import pyarrow.csv\npyarrow.csv.write_csv(table, sys.argv[2])",
        "arrow" => "import pyarrow.ipc\nwith pyarrow.OSFile(sys.argv[2], 'wb') as sink, pyarrow.ipc.new_file(sink, table.schema) as writer:\n    writer.write_table(table)",
        _ => "table.to_pandas().to_json(sys.argv[2], orient='records', lines=True, date_format='iso')",
    };
    format!("import sys, pyarrow\n{read}\n{write}")
}

fn spreadsheet(tool: &str, job: &Job) -> String {
    let read = match tool {
        "python_calamine" => "from python_calamine import CalamineWorkbook\nrows = CalamineWorkbook.from_path(sys.argv[1]).get_sheet_by_index(0).to_python()",
        _ => "from openpyxl import load_workbook\nrows = list(load_workbook(sys.argv[1], read_only=True, data_only=True).active.iter_rows(values_only=True))",
    };
    let write = match job.workload.to {
        "parquet" => format!(
            "import pyarrow\ntable = pyarrow.table([pyarrow.array(column) for column in zip(*rows[1:])], names=list(rows[0]))\n{}",
            pyarrow_parquet(job.workload.codec)
        ),
        _ => "import csv\nwith open(sys.argv[2], 'w', newline='', encoding='utf-8') as sink:\n    csv.writer(sink).writerows(rows)".into(),
    };
    format!("import sys\n{read}\n{write}")
}

pub(super) fn invocation(tool: &Tool, job: &Job, dir: &Path) -> Invocation {
    let out = dir.join(format!("out.{}", job.workload.to));
    let (input, target) = (job.input.display().to_string(), out.display().to_string());
    let mut argv = vec![tool.path.display().to_string()];
    let mut env = Vec::new();
    let mut stdout = None;
    let python = |code: String| vec!["-c".into(), code, input.clone(), target.clone()];
    let threads = if job.single && (job.workload.to == "parquet" || tool.id == "pandas_pyarrow") {
        PYARROW_SINGLE
    } else {
        ""
    };
    argv.extend(match tool.id {
        "iqleb" => {
            if job.single {
                env.extend([
                    ("IQLEB_CPU_BUDGET", "1"),
                    ("IQLEB_PARQUET_JOBS", "1"),
                    ("IQLEB_TEXT_PARALLEL_JOBS", "1"),
                ]);
            }
            iqleb(job, &input, &target, &dir.display().to_string())
        }
        "duckdb" => duckdb(job, &out, dir),
        "polars" => {
            if job.single {
                env.push(("POLARS_MAX_THREADS", "1"));
            }
            python(polars(job))
        }
        "pandas_pyarrow" => {
            if job.single {
                env.push(("OMP_NUM_THREADS", "1"));
            }
            python(format!("{threads}{}", pandas_pyarrow(job)))
        }
        "python_calamine" | "python_openpyxl" => {
            if job.single {
                env.push(("RAYON_NUM_THREADS", "1"));
            }
            python(format!("{threads}{}", spreadsheet(tool.id, job)))
        }
        "qsv" => {
            let mut args = strings(&["tojsonl", &input, "-o", &target]);
            if job.single {
                env.push(("RAYON_NUM_THREADS", "1"));
                args.extend(strings(&["-j", "1"]));
            }
            args
        }
        "miller" => {
            stdout = Some(out);
            strings(&["--icsv", "--ojsonl", "put", MILLER_BOOLEAN, &input])
        }
        _ => {
            if job.single {
                env.push(("MAX_CONCURRENCY", "1"));
            }
            strings(&[
                "--headless",
                "--convert-to",
                job.workload.to,
                "--outdir",
                &dir.display().to_string(),
                &input,
            ])
        }
    });
    Invocation { argv, env, stdout }
}

pub(super) fn missing_part(tool: &Tool, job: &Job) -> Option<String> {
    if tool.id != "iqleb" && ["avro", "orc"].contains(&job.format) {
        return Some(format!("no {} command reads {} yet", tool.id, job.format));
    }
    let sql = format!("{DUCKDB_OFFLINE}LOAD sqlite; SELECT 1;");
    (tool.id == "duckdb"
        && !job.tables.is_empty()
        && stdout_of(&tool.path, &["-c", &sql]).is_none())
    .then(|| "duckdb has no sqlite extension installed, and the run stays offline".into())
}
