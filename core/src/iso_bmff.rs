pub(crate) mod tables;

pub(crate) type FourCc = [u8; 4];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fault {
    Short,
    TooShort(FourCc),
    Overrun(FourCc),
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Header {
    pub kind: FourCc,
    pub header_len: usize,
    pub total: usize,
}

pub(crate) fn read_header(rest: &[u8]) -> Result<Header, Fault> {
    let (Some(size), Some(kind)) = (rest.get(..4), rest.get(4..8)) else {
        return Err(Fault::Short);
    };
    let size = u32::from_be_bytes(size.try_into().map_err(|_| Fault::Short)?);
    let kind: FourCc = kind.try_into().map_err(|_| Fault::Short)?;
    let (header_len, total) = match size {
        0 => (8, rest.len()),
        1 => {
            let large = rest.get(8..16).ok_or(Fault::Short)?;
            let large = u64::from_be_bytes(large.try_into().map_err(|_| Fault::Short)?);
            (
                16,
                usize::try_from(large).map_err(|_| Fault::TooShort(kind))?,
            )
        }
        size => (8, size as usize),
    };
    if total < header_len {
        return Err(Fault::TooShort(kind));
    }
    if total > rest.len() {
        return Err(Fault::Overrun(kind));
    }
    Ok(Header {
        kind,
        header_len,
        total,
    })
}

pub(crate) struct Siblings<'a> {
    rest: &'a [u8],
}

impl<'a> Siblings<'a> {
    pub(crate) fn new(data: &'a [u8]) -> Self {
        Self { rest: data }
    }

    pub(crate) fn remaining(&self) -> usize {
        self.rest.len()
    }

    pub(crate) fn next_box(&mut self) -> Result<(FourCc, &'a [u8]), Fault> {
        let rest = self.rest;
        let header = read_header(rest)?;
        self.rest = &rest[header.total..];
        Ok((header.kind, &rest[header.header_len..header.total]))
    }
}
