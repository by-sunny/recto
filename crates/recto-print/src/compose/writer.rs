use std::io::{self, Write};

const HEADER: &[u8] = b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n";

pub(super) struct FileWriter<'a> {
    output: &'a mut dyn Write,
    position: u64,
    offsets: Vec<u64>,
}

impl<'a> FileWriter<'a> {
    pub fn start(output: &'a mut dyn Write) -> io::Result<Self> {
        let mut writer = Self {
            output,
            position: 0,
            offsets: Vec::new(),
        };
        writer.put(HEADER)?;
        Ok(writer)
    }

    pub fn reserve(&mut self) -> u32 {
        self.offsets.push(0);
        self.offsets.len() as u32
    }

    pub fn write(&mut self, number: u32, body: &[u8]) -> io::Result<()> {
        self.begin(number)?;
        self.put(body)?;
        self.put(b"\nendobj\n")
    }

    pub fn write_stream(&mut self, number: u32, entries: &[u8], data: &[u8]) -> io::Result<()> {
        self.begin(number)?;
        self.put(b"<<")?;
        self.put(entries)?;
        self.put(format!(" /Length {} >>\nstream\n", data.len()).as_bytes())?;
        self.put(data)?;
        self.put(b"\nendstream\nendobj\n")
    }

    pub fn finish(mut self, catalog: u32) -> io::Result<()> {
        let start = self.position;
        let mut table = format!("xref\n0 {}\n0000000000 65535 f \n", self.offsets.len() + 1);
        for offset in &self.offsets {
            let kind = if *offset == 0 { "65535 f" } else { "00000 n" };
            table.push_str(&format!("{offset:010} {kind} \n"));
        }
        table.push_str(&format!(
            "trailer\n<< /Size {} /Root {catalog} 0 R >>\nstartxref\n{start}\n%%EOF\n",
            self.offsets.len() + 1
        ));
        self.put(table.as_bytes())?;
        self.output.flush()
    }

    fn begin(&mut self, number: u32) -> io::Result<()> {
        if let Some(offset) = self.offsets.get_mut(number as usize - 1) {
            *offset = self.position;
        }
        self.put(format!("{number} 0 obj\n").as_bytes())
    }

    fn put(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.output.write_all(bytes)?;
        self.position += bytes.len() as u64;
        Ok(())
    }
}

pub(super) fn put_name(output: &mut Vec<u8>, name: &[u8]) {
    output.push(b'/');
    for &byte in name {
        let regular = byte.is_ascii_graphic()
            && !matches!(
                byte,
                b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%' | b'#'
            );
        if regular {
            output.push(byte);
        } else {
            output.extend_from_slice(format!("#{byte:02X}").as_bytes());
        }
    }
}

pub(super) fn put_string(output: &mut Vec<u8>, bytes: &[u8]) {
    output.push(b'<');
    for byte in bytes {
        output.extend_from_slice(format!("{byte:02X}").as_bytes());
    }
    output.push(b'>');
}

pub(super) fn put_number(output: &mut Vec<u8>, number: f64) {
    let number = if number.is_finite() {
        number.clamp(-1e15, 1e15)
    } else {
        0.0
    };
    if number == 0.0 {
        output.push(b'0');
    } else {
        output.extend_from_slice(number.to_string().as_bytes());
    }
}

pub(super) fn put_numbers(output: &mut Vec<u8>, numbers: &[f64]) {
    for (index, number) in numbers.iter().enumerate() {
        if index > 0 {
            output.push(b' ');
        }
        put_number(output, (number * 1e8).round() / 1e8);
    }
}
