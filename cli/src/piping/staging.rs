use super::*;

pub(super) const MAX_STAGED_STDIN_BYTES: u64 = 32 * 1024 * 1024 * 1024;

pub(super) const STAGE_CHUNK_BYTES: usize = 64 * 1024;

pub(super) const STAGE_CANCEL_POLL: Duration = Duration::from_millis(100);

pub(super) struct StagedSidecars(pub(super) PathBuf);

impl Drop for StagedSidecars {
    fn drop(&mut self) {
        for suffix in ["-wal", "-shm"] {
            let mut sidecar = self.0.clone().into_os_string();
            sidecar.push(suffix);
            let _ = std::fs::remove_file(sidecar);
        }
    }
}

pub(super) fn temp_refusal(cause: std::io::Error) -> String {
    format!(
        "{} Or pass the file as a path instead of standard input.",
        IqlebError::temp_unusable("standard input's temporary copy", cause)
    )
}

pub(super) fn read_error_of_stdin(
    format: InputFormat,
    extension: Option<&str>,
    csv: &CsvOptions,
    target: Option<OutputFormat>,
) -> Result<(InputFormat, Option<StagedStdin>), String> {
    let undecided = match format {
        InputFormat::Xml => true,
        InputFormat::Txt => target.is_some_and(|target| crate::refine::refuses(format, target)),
        _ => false,
    };
    if !undecided {
        return Ok((format, None));
    }
    let staged = stage_stdin(extension.unwrap_or_default())?;
    match crate::refine::refined_format(staged.path(), format, csv, target) {
        Ok(refined) => Ok((refined, Some(staged))),
        Err(error) => Err(relabel_staged(
            &conversion_failure(&error),
            Some(staged.path()),
        )),
    }
}

pub(super) type StagedStdin = tempfile::NamedTempFile<ClaimedFile>;

pub(super) fn stage_stdin(extension: &str) -> Result<StagedStdin, String> {
    let temp = tempfile::Builder::new()
        .prefix("iqleb-stdin-")
        .suffix(&format!(".{extension}"))
        .make(ClaimedFile::reserve)
        .map_err(temp_refusal)?;
    stage_into(temp, &mut StdinPump::start(), staged_stdin_budget())
}

pub(super) struct StdinPump {
    chunks: Option<Receiver<std::io::Result<Vec<u8>>>>,
    pending: Vec<u8>,
    offset: usize,
}

impl StdinPump {
    fn start() -> StdinPump {
        let (sender, chunks) = sync_channel(4);
        let started = std::thread::Builder::new().spawn(move || {
            let mut stdin = std::io::stdin().lock();
            loop {
                let mut buffer = vec![0u8; STAGE_CHUNK_BYTES];
                let message = match stdin.read(&mut buffer) {
                    Ok(0) => return,
                    Ok(filled) => {
                        buffer.truncate(filled);
                        Ok(buffer)
                    }
                    Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                    Err(error) => Err(error),
                };
                let failed = message.is_err();
                if sender.send(message).is_err() || failed {
                    return;
                }
            }
        });
        StdinPump {
            chunks: started.is_ok().then_some(chunks),
            pending: Vec::new(),
            offset: 0,
        }
    }
}

impl Read for StdinPump {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let Some(chunks) = &self.chunks else {
            return std::io::stdin().lock().read(buffer);
        };
        if self.offset == self.pending.len() {
            match chunks.recv_timeout(STAGE_CANCEL_POLL) {
                Ok(chunk) => {
                    self.pending = chunk?;
                    self.offset = 0;
                }
                Err(RecvTimeoutError::Timeout) => return Err(ErrorKind::Interrupted.into()),
                Err(RecvTimeoutError::Disconnected) => return Ok(0),
            }
        }
        let n = buffer.len().min(self.pending.len() - self.offset);
        buffer[..n].copy_from_slice(&self.pending[self.offset..self.offset + n]);
        self.offset += n;
        Ok(n)
    }
}

pub(super) fn staged_stdin_budget() -> u64 {
    budget_from_override(std::env::var("IQLEB_STDIN_STAGE_MAX_BYTES").ok().as_deref())
}

pub(super) fn budget_from_override(value: Option<&str>) -> u64 {
    value
        .and_then(|value| value.parse::<u64>().ok())
        .filter(|budget| *budget > 0)
        .unwrap_or(MAX_STAGED_STDIN_BYTES)
}

pub(super) fn stage_into<F>(
    temp: tempfile::NamedTempFile<F>,
    source: &mut impl Read,
    budget: u64,
) -> Result<tempfile::NamedTempFile<F>, String> {
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(temp.path())
        .map_err(temp_refusal)?;
    copy_bounded(source, &mut file, budget)?;
    Ok(temp)
}

pub(super) fn copy_bounded(
    source: &mut impl Read,
    destination: &mut impl Write,
    budget: u64,
) -> Result<(), String> {
    let mut buffer = vec![0u8; STAGE_CHUNK_BYTES];
    let mut staged: u64 = 0;
    loop {
        if CANCELLATION.is_cancelled() {
            return Err(
                "Converting standard input was cancelled while it was being staged — nothing was written to the destination."
                    .to_string(),
            );
        }
        let filled = match source.read(&mut buffer) {
            Ok(0) => break,
            Ok(filled) => filled,
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) => return Err(format!("could not read standard input: {error}")),
        };
        staged = staged.saturating_add(filled as u64);
        if staged > budget {
            return Err(format!(
                "standard input is larger than the {} ({budget} bytes) staging limit — write it to a file and convert that file instead.",
                human_bytes(budget)
            ));
        }
        destination
            .write_all(&buffer[..filled])
            .map_err(temp_refusal)?;
    }
    destination.flush().map_err(temp_refusal)
}
