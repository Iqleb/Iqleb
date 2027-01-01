use super::*;

pub(super) struct StreamSink<'a, 'b> {
    pub(super) out: &'a mut Vec<u8>,
    pub(super) start: usize,
    pub(super) charged: usize,
    pub(super) source_len: u64,
    pub(super) budget: &'a mut PdfBudget<'b>,
}

impl StreamSink<'_, '_> {
    pub(super) fn extend(&mut self, bytes: &[u8]) -> Result<(), SafetyError> {
        let end = self.out.len() + bytes.len();
        if end - self.charged >= DECODE_CHUNK_BYTES {
            self.charge(end)?;
        }
        self.out.extend_from_slice(bytes);
        Ok(())
    }

    pub(super) fn finish(&mut self) -> Result<(), SafetyError> {
        self.charge(self.out.len())
    }

    fn charge(&mut self, end: usize) -> Result<(), SafetyError> {
        let pending = (end - self.charged) as u64;
        if pending == 0 {
            return Ok(());
        }
        self.budget.decoded_stream_chunk(
            self.source_len,
            (self.charged - self.start) as u64,
            pending,
        )?;
        self.budget.retain(pending)?;
        self.charged = end;
        Ok(())
    }
}

#[derive(Clone, Copy)]
pub(in crate::rich_content::pdf) struct StreamOrigin {
    pub(in crate::rich_content::pdf) object: u32,
    pub(in crate::rich_content::pdf) page: Option<u32>,
}

impl std::fmt::Display for StreamOrigin {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{} 0 obj", self.object)?;
        match self.page {
            Some(page) => write!(formatter, ", page {page}"),
            None => Ok(()),
        }
    }
}

pub(super) fn decode_flate(
    input: &[u8],
    origin: StreamOrigin,
    mut predictor: Option<Predictor>,
    sink: &mut StreamSink<'_, '_>,
    control: &WorkControl,
) -> Result<(), SafetyError> {
    if input.is_empty() {
        return Ok(());
    }
    let undecodable = || {
        unsupported_content(format!(
            "Flate content stream could not be decoded ({origin})"
        ))
    };
    let deflate = match input {
        [cmf, flg, deflate @ ..]
            if cmf & 0x8F == 0x08
                && flg & 0x20 == 0
                && u16::from_be_bytes([*cmf, *flg]) % 31 == 0 =>
        {
            deflate
        }
        _ => return Err(undecodable()),
    };
    let mut inflate = Decompress::new(false);
    let mut buffer = [0u8; DECODE_CHUNK_BYTES];
    loop {
        control.checkpoint()?;
        let (input_before, output_before) = (inflate.total_in(), inflate.total_out());
        let status = inflate
            .decompress(
                &deflate[input_before as usize..],
                &mut buffer,
                FlushDecompress::None,
            )
            .map_err(|_| undecodable())?;
        let read = (inflate.total_out() - output_before) as usize;
        match predictor.as_mut() {
            Some(predictor) => predictor.feed(&buffer[..read], sink)?,
            None => sink.extend(&buffer[..read])?,
        }
        if status == Status::StreamEnd || (read == 0 && ends_at_flush(&mut inflate, deflate)) {
            return predictor.map_or(Ok(()), |predictor| predictor.finish());
        }
        if read == 0 {
            return Err(unsupported_content(format!("Flate content stream ends inside its deflate data; the stream is truncated or damaged ({origin})")));
        }
    }
}

fn ends_at_flush(inflate: &mut Decompress, deflate: &[u8]) -> bool {
    const SYNC_MARKER: [u8; 4] = [0, 0, 0xff, 0xff];
    const FINAL_EMPTY_BLOCK: [u8; 5] = [1, 0, 0, 0xff, 0xff];
    deflate.ends_with(&SYNC_MARKER)
        && matches!(
            inflate.decompress(&FINAL_EMPTY_BLOCK, &mut [], FlushDecompress::None),
            Ok(Status::StreamEnd)
        )
}
