use miniz_oxide::deflate::compress_to_vec_zlib;
use miniz_oxide::deflate::core::{CompressorOxide, create_comp_flags_from_zip_params};
use miniz_oxide::deflate::stream::deflate;
use miniz_oxide::{DataFormat, MZFlush};
use std::fmt::Write;

const MEGABYTE: usize = 1024 * 1024;
const PAGE: &str = "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 400] /Contents 4 0 R \
    /Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >>";

#[derive(Default)]
pub struct Packed {
    pub plain: Vec<(u32, String)>,
    pub packed: Vec<(u32, String)>,
    pub padding_megabytes: usize,
    pub content_megabytes: usize,
    pub misplaced: Vec<u32>,
    pub unlisted: Vec<(u32, String)>,
}

impl Packed {
    pub fn page_with(entries: &str) -> (u32, String) {
        (3, format!("{PAGE} {entries} >>"))
    }

    pub fn around(page: (u32, String)) -> Vec<(u32, String)> {
        vec![
            (1, "<< /Type /Catalog /Pages 2 0 R >>".to_owned()),
            (2, "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned()),
            page,
        ]
    }

    pub fn bytes(&self) -> Vec<u8> {
        let content = "BT /F1 20 Tf 40 300 Td (Hello) Tj ET";
        let container = 90;
        let mut file = b"%PDF-1.7\n".to_vec();
        let mut rows = vec![[0_u8; 7]; 100];
        let mut add = |file: &mut Vec<u8>, number: u32, body: &[u8]| {
            let start = (file.len() as u32).to_be_bytes();
            rows[number as usize] = [1, start[0], start[1], start[2], start[3], 0, 0];
            file.extend(format!("{number} 0 obj\n").bytes());
            file.extend_from_slice(body);
            file.extend_from_slice(b"\nendobj\n");
        };
        for (number, body) in &self.plain {
            add(&mut file, *number, body.as_bytes());
        }
        let content = twice_compressed(content.as_bytes(), self.content_megabytes);
        add(&mut file, 4, &stream("", &content));

        let (mut head, mut body) = (String::new(), String::new());
        for (number, object) in &self.packed {
            let _ = write!(head, "{number} {} ", body.len());
            let _ = write!(body, "{object} ");
        }
        let data = twice_compressed(format!("{head}{body}").as_bytes(), self.padding_megabytes);
        let kind = if self.unlisted.is_empty() {
            "/Type /ObjStm"
        } else {
            ""
        };
        let entries = format!("{kind} /N {} /First {}", self.packed.len(), head.len());
        add(&mut file, container, &stream(&entries, &data));

        for (index, (number, _)) in self.packed.iter().enumerate() {
            let holder = container.to_be_bytes();
            rows[*number as usize] = [
                2,
                holder[0],
                holder[1],
                holder[2],
                holder[3],
                0,
                index as u8,
            ];
        }
        for number in &self.misplaced {
            rows[*number as usize] = [1, 0, 0, 0, 2, 0, 0];
        }
        for (number, body) in &self.unlisted {
            file.extend(format!("{number} 0 obj\n{body}\nendobj\n").bytes());
        }
        let start = file.len();
        let own = (start as u32).to_be_bytes();
        rows[99] = [1, own[0], own[1], own[2], own[3], 0, 0];
        let table = rows.concat();
        file.extend(
            format!(
                "99 0 obj\n<< /Type /XRef /W [1 4 2] /Size 100 /Root 1 0 R /Length {} >>\nstream\n",
                table.len()
            )
            .bytes(),
        );
        file.extend_from_slice(&table);
        file.extend(format!("\nendstream\nendobj\nstartxref\n{start}\n%%EOF\n").bytes());
        file
    }
}

fn stream(entries: &str, data: &[u8]) -> Vec<u8> {
    let filters = "/Filter [/FlateDecode /FlateDecode]";
    let length = data.len();
    let head = format!("<< {entries} {filters} /Length {length} >>\nstream\n");
    [head.as_bytes(), data, b"\nendstream"].concat()
}

fn twice_compressed(start: &[u8], padding_megabytes: usize) -> Vec<u8> {
    compress_to_vec_zlib(&compressed(start, padding_megabytes), 9)
}

fn compressed(start: &[u8], padding_megabytes: usize) -> Vec<u8> {
    let window_bits = DataFormat::Zlib.to_window_bits();
    let mut compressor = CompressorOxide::new(create_comp_flags_from_zip_params(9, window_bits, 0));
    let padding = vec![b' '; MEGABYTE];
    let parts = std::iter::once(start).chain((0..padding_megabytes).map(|_| padding.as_slice()));
    let mut output = Vec::new();
    let mut room = vec![0; 64 * 1024];
    for part in parts {
        let mut rest = part;
        while !rest.is_empty() {
            let step = deflate(&mut compressor, rest, &mut room, MZFlush::None);
            rest = &rest[step.bytes_consumed..];
            output.extend_from_slice(&room[..step.bytes_written]);
        }
    }
    loop {
        let step = deflate(&mut compressor, &[], &mut room, MZFlush::Finish);
        output.extend_from_slice(&room[..step.bytes_written]);
        if step.bytes_written == 0 || step.status.is_ok_and(|status| status as i32 == 1) {
            return output;
        }
    }
}
