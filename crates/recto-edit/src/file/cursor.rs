use recto_document::hayro_syntax::object::{Dict, FromBytes, ObjectIdentifier};

pub(crate) struct Cursor<'a> {
    bytes: &'a [u8],
    position: usize,
}

impl<'a> Cursor<'a> {
    pub fn at(bytes: &'a [u8], position: usize) -> Self {
        Self { bytes, position }
    }

    pub fn position(&self) -> usize {
        self.position
    }

    pub fn rest(&self) -> &'a [u8] {
        self.bytes.get(self.position..).unwrap_or_default()
    }

    pub fn take(&mut self, length: usize) -> Option<&'a [u8]> {
        let taken = self.rest().get(..length)?;
        self.position += length;
        Some(taken)
    }

    pub fn skip_space(&mut self) {
        while let Some(&byte) = self.rest().first() {
            if is_space(byte) {
                self.position += 1;
            } else if byte == b'%' {
                self.position += self
                    .rest()
                    .iter()
                    .position(|byte| matches!(byte, b'\r' | b'\n'))
                    .unwrap_or(self.rest().len());
            } else {
                break;
            }
        }
    }

    pub fn keyword(&mut self, keyword: &[u8]) -> bool {
        self.skip_space();
        let found = self.rest().starts_with(keyword);
        if found {
            self.position += keyword.len();
        }
        found
    }

    pub fn number(&mut self) -> Option<u64> {
        self.skip_space();
        let digits = self
            .rest()
            .iter()
            .take_while(|byte| byte.is_ascii_digit())
            .count();
        let text = std::str::from_utf8(self.take(digits)?).ok()?;
        text.parse().ok()
    }

    pub fn object_header(&mut self) -> Option<ObjectIdentifier> {
        let number = u32::try_from(self.number()?).ok()?;
        let generation = i32::try_from(self.number()?).ok()?;
        self.keyword(b"obj")
            .then(|| ObjectIdentifier::new(number, generation))
    }

    pub fn dictionary(&mut self) -> Option<Dict<'a>> {
        self.skip_space();
        if !self.rest().starts_with(b"<<") {
            return None;
        }
        let dictionary = Dict::from_bytes(self.rest())?;
        self.position += dictionary.data().len();
        Some(dictionary)
    }

    pub fn stream_start(&mut self) -> bool {
        if !self.keyword(b"stream") {
            return false;
        }
        match self.rest() {
            [b'\r', b'\n', ..] => self.position += 2,
            [b'\r' | b'\n', ..] => self.position += 1,
            _ => {}
        }
        true
    }

    pub fn stream_with_length(&mut self, length: usize) -> Option<&'a [u8]> {
        let start = self.position;
        if let Some(data) = self.take(length)
            && self.keyword(b"endstream")
        {
            return Some(data);
        }
        self.position = start;
        None
    }

    pub fn stream_data(&mut self, dictionary: &Dict<'_>) -> Option<&'a [u8]> {
        if !self.stream_start() {
            return None;
        }
        let length = dictionary.get::<u32>("Length");
        length
            .and_then(|length| self.stream_with_length(length as usize))
            .or_else(|| {
                let length = find(self.rest(), b"endstream").unwrap_or(self.rest().len());
                self.take(length)
            })
    }
}

pub(crate) fn is_space(byte: u8) -> bool {
    matches!(byte, b'\0' | b'\t' | b'\n' | b'\x0C' | b'\r' | b' ')
}

pub(crate) fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    let first = *needle.first()?;
    let mut start = 0;
    while let Some(offset) = haystack
        .get(start..)?
        .iter()
        .position(|byte| *byte == first)
    {
        let candidate = start + offset;
        if haystack[candidate..].starts_with(needle) {
            return Some(candidate);
        }
        start = candidate + 1;
    }
    None
}

pub(crate) fn find_last(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .rposition(|window| window == needle)
}
