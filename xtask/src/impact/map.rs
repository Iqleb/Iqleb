use std::collections::BTreeSet;

use super::Key;

const TITLE: &str = "iqleb-test-map 1";

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Read {
    File(String),
    Listing(String),
    Missing(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Trace {
    pub(crate) binary: String,
    pub(crate) test: String,
    pub(crate) complete: bool,
    pub(crate) reads: BTreeSet<Read>,
    pub(crate) functions: BTreeSet<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TestMap {
    pub(crate) commit: String,
    pub(crate) functions: Vec<Key>,
    pub(crate) traces: Vec<Trace>,
}

impl Read {
    fn encode(&self) -> String {
        match self {
            Read::File(path) => format!("f{path}"),
            Read::Listing(path) => format!("l{path}"),
            Read::Missing(path) => format!("m{path}"),
        }
    }

    fn decode(text: &str) -> Option<Self> {
        let path = text.get(1..)?.to_string();
        match text.get(..1)? {
            "f" => Some(Read::File(path)),
            "l" => Some(Read::Listing(path)),
            "m" => Some(Read::Missing(path)),
            _ => None,
        }
    }
}

impl Trace {
    fn encode(&self) -> String {
        let reads: Vec<String> = self.reads.iter().map(Read::encode).collect();
        let mut last = 0;
        let steps: Vec<String> = self
            .functions
            .iter()
            .map(|id| (id - std::mem::replace(&mut last, *id)).to_string())
            .collect();
        format!(
            "{}\t{}\t{}\t{}\t{}\n",
            self.binary,
            self.test,
            u8::from(self.complete),
            reads.join("|"),
            steps.join(" ")
        )
    }

    fn decode(line: &str, functions: usize) -> Option<Self> {
        let [binary, test, complete, reads, steps] =
            line.split('\t').collect::<Vec<_>>().try_into().ok()?;
        let mut last = 0u32;
        let ids = steps.split_whitespace().map(|step| {
            last = last.checked_add(step.parse().ok()?)?;
            ((last as usize) < functions).then_some(last)
        });
        Some(Trace {
            binary: binary.to_string(),
            test: test.to_string(),
            functions: ids.collect::<Option<_>>()?,
            complete: complete == "1",
            reads: reads
                .split('|')
                .filter(|read| !read.is_empty())
                .map(Read::decode)
                .collect::<Option<_>>()?,
        })
    }
}

impl TestMap {
    pub(crate) fn encode(&self) -> String {
        let mut text = format!("{TITLE}\t{}\t{}\n", self.commit, self.functions.len());
        for (path, key) in &self.functions {
            text.push_str(&format!("{path}\t{key}\n"));
        }
        text.extend(self.traces.iter().map(Trace::encode));
        text
    }

    pub(crate) fn decode(text: &str) -> Result<Self, String> {
        let mut lines = text.lines();
        let header: Vec<&str> = lines.next().unwrap_or("").split('\t').collect();
        let [TITLE, commit, count] = header[..] else {
            return Err("the test map has another version".to_string());
        };
        let count = count.parse().unwrap_or(usize::MAX);
        let functions: Vec<Key> = lines
            .by_ref()
            .take(count)
            .filter_map(|line| line.split_once('\t'))
            .map(|(path, key)| (path.to_string(), key.to_string()))
            .collect();
        let traces: Option<Vec<Trace>> = lines.map(|line| Trace::decode(line, count)).collect();
        match traces {
            Some(traces) if functions.len() == count => Ok(TestMap {
                commit: commit.to_string(),
                functions,
                traces,
            }),
            _ => Err("the test map is damaged".to_string()),
        }
    }
}
