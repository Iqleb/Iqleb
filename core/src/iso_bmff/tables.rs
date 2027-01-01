#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TableFault {
    NoVersion,
    NoCount,
    Overcount,
}

struct Rows<'a> {
    count: u32,
    data: &'a [u8],
}

fn rows(body: &[u8], row_len: usize) -> Result<Rows<'_>, TableFault> {
    let rest = body.get(4..).ok_or(TableFault::NoVersion)?;
    let count = word(rest.get(..4).ok_or(TableFault::NoCount)?);
    let data = &rest[4..];
    if (count as usize).saturating_mul(row_len) > data.len() {
        return Err(TableFault::Overcount);
    }
    Ok(Rows { count, data })
}

fn word(bytes: &[u8]) -> u32 {
    let mut out = [0; 4];
    out.copy_from_slice(&bytes[..4]);
    u32::from_be_bytes(out)
}

fn wide(bytes: &[u8]) -> u64 {
    let mut out = [0; 8];
    out.copy_from_slice(&bytes[..8]);
    u64::from_be_bytes(out)
}

pub(crate) fn chunk_offsets(
    body: &[u8],
    is_64_bit: bool,
) -> Result<(u32, impl Iterator<Item = u64> + '_), TableFault> {
    let row_len = if is_64_bit { 8 } else { 4 };
    let found = rows(body, row_len)?;
    let offsets = found
        .data
        .chunks_exact(row_len)
        .take(found.count as usize)
        .map(move |row| {
            if is_64_bit {
                wide(row)
            } else {
                u64::from(word(row))
            }
        });
    Ok((found.count, offsets))
}

pub(crate) fn sample_to_chunk(
    body: &[u8],
) -> Result<(u32, impl Iterator<Item = (u32, u32, u32)> + '_), TableFault> {
    let found = rows(body, 12)?;
    let runs = found
        .data
        .as_chunks::<12>()
        .0
        .iter()
        .take(found.count as usize)
        .map(|row| (word(row), word(&row[4..]), word(&row[8..])));
    Ok((found.count, runs))
}

pub(crate) fn time_to_sample(
    body: &[u8],
) -> Result<(u32, impl Iterator<Item = (u32, u32)> + '_), TableFault> {
    let found = rows(body, 8)?;
    let timings = found
        .data
        .as_chunks::<8>()
        .0
        .iter()
        .take(found.count as usize)
        .map(|row| (word(row), word(&row[4..])));
    Ok((found.count, timings))
}

pub(crate) struct SampleSizes<'a> {
    pub fixed: u32,
    pub count: u32,
    entries: &'a [u8],
}

impl<'a> SampleSizes<'a> {
    pub(crate) fn fits(&self) -> bool {
        (self.count as usize).saturating_mul(4) <= self.entries.len()
    }

    pub(crate) fn sizes(&self) -> impl Iterator<Item = u32> + 'a {
        self.entries
            .as_chunks::<4>()
            .0
            .iter()
            .take(self.count as usize)
            .map(|row| word(row))
    }
}

pub(crate) fn sample_sizes(body: &[u8]) -> Result<SampleSizes<'_>, TableFault> {
    let rest = body.get(4..).ok_or(TableFault::NoVersion)?;
    let fixed = word(rest.get(..4).ok_or(TableFault::NoCount)?);
    let count = word(rest.get(4..8).ok_or(TableFault::NoCount)?);
    Ok(SampleSizes {
        fixed,
        count,
        entries: &rest[8..],
    })
}

pub(crate) type EditRow = (u64, i64, i16, i16);

pub(crate) fn edit_list(
    body: &[u8],
) -> Result<(u32, impl Iterator<Item = EditRow> + '_), TableFault> {
    let wide_rows = body.first() == Some(&1);
    let row_len = if wide_rows { 20 } else { 12 };
    let found = rows(body, row_len)?;
    let edits = found
        .data
        .chunks_exact(row_len)
        .take(found.count as usize)
        .map(move |row| {
            let (duration, media, rate) = if wide_rows {
                (wide(row), wide(&row[8..]) as i64, &row[16..])
            } else {
                (
                    u64::from(word(row)),
                    i64::from(word(&row[4..]) as i32),
                    &row[8..],
                )
            };
            (
                duration,
                media,
                i16::from_be_bytes([rate[0], rate[1]]),
                i16::from_be_bytes([rate[2], rate[3]]),
            )
        });
    Ok((found.count, edits))
}

#[cfg(test)]
mod tests;
