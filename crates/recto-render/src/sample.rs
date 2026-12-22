use recto_document::Document;
use std::fmt::Write;

pub(crate) struct Sample {
    objects: Vec<Vec<u8>>,
    pages: Vec<usize>,
}

impl Sample {
    pub fn new() -> Self {
        let mut sample = Self {
            objects: Vec::new(),
            pages: Vec::new(),
        };
        sample.add("");
        sample.add("");
        sample
    }

    pub fn add(&mut self, object: impl Into<Vec<u8>>) -> usize {
        self.objects.push(object.into());
        self.objects.len()
    }

    pub fn add_stream(&mut self, dict: &str, data: &[u8]) -> usize {
        let mut object = format!("<< {dict} /Length {} >>\nstream\n", data.len()).into_bytes();
        object.extend_from_slice(data);
        object.extend_from_slice(b"\nendstream");
        self.add(object)
    }

    pub fn add_image(&mut self, width: usize, height: usize, rgb: &[u8]) -> usize {
        self.add_stream(
            &format!(
                "/Type /XObject /Subtype /Image /Width {width} /Height {height} \
                 /ColorSpace /DeviceRGB /BitsPerComponent 8"
            ),
            rgb,
        )
    }

    pub fn add_page(&mut self, width: u32, height: u32, resources: &str, content: &str) -> usize {
        let content = self.add_stream("", content.as_bytes());
        self.add_page_with(&format!(
            "/MediaBox [0 0 {width} {height}] \
             /Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> \
             {resources} >> /Contents {content} 0 R"
        ));
        content
    }

    pub fn add_page_with(&mut self, entries: &str) {
        let page = self.add(format!("<< /Type /Page /Parent 2 0 R {entries} >>"));
        self.pages.push(page);
    }

    pub fn bytes(mut self) -> Vec<u8> {
        let mut kids = String::new();
        for page in &self.pages {
            let _ = write!(kids, "{page} 0 R ");
        }
        self.objects[0] = b"<< /Type /Catalog /Pages 2 0 R >>".to_vec();
        self.objects[1] = format!(
            "<< /Type /Pages /Kids [{kids}] /Count {} >>",
            self.pages.len()
        )
        .into_bytes();
        let mut file = b"%PDF-1.7\n".to_vec();
        let mut offsets = Vec::new();
        for (index, object) in self.objects.iter().enumerate() {
            offsets.push(file.len());
            file.extend_from_slice(format!("{} 0 obj\n", index + 1).as_bytes());
            file.extend_from_slice(object);
            file.extend_from_slice(b"\nendobj\n");
        }
        let start = file.len();
        let mut table = format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1);
        for offset in &offsets {
            let _ = writeln!(table, "{offset:010} 00000 n ");
        }
        let _ = write!(
            table,
            "trailer << /Size {} /Root 1 0 R >>\nstartxref\n{start}\n%%EOF",
            offsets.len() + 1
        );
        file.extend_from_slice(table.as_bytes());
        file
    }

    pub fn document(self) -> Document {
        Document::from_bytes(self.bytes(), None).expect("the sample is valid")
    }
}

pub(crate) fn colorful_photo(width: usize, height: usize) -> Vec<u8> {
    (0..width * height)
        .flat_map(|at| {
            let (x, y) = (at % width, at / width);
            let wave = |phase: f32, step: f32| {
                let value = (x as f32 / width as f32 * 7.0 + phase).sin()
                    * (y as f32 / height as f32 * step + phase).cos();
                (127.0 + 120.0 * value) as u8
            };
            [wave(0.0, 5.0), wave(1.3, 9.0), wave(2.6, 3.0)]
        })
        .collect()
}

pub(crate) fn mixed_page() -> Document {
    let mut sample = Sample::new();
    let photo = sample.add_image(200, 150, &colorful_photo(200, 150));
    let mut content = String::new();
    for (index, size) in [7.0, 9.3, 11.1, 14.0, 23.7, 41.3].iter().enumerate() {
        let _ = writeln!(
            content,
            "BT /F1 {size} Tf {} {} Td (Sphinx of black quartz, judge my vow {index}) Tj ET",
            31.4 + index as f32 * 3.3,
            770.0 - index as f32 * 47.7
        );
    }
    for index in 0..40 {
        let y = 480.0 - index as f32 * 9.7;
        let _ = writeln!(
            content,
            "0.{index:02} 0.2 0.7 RG {} w 20 {y} m 300 {} l S",
            0.1 + index as f32 * 0.1,
            y - 37.0
        );
    }
    let _ = writeln!(
        content,
        "q 251.3 0 0 187.9 310.7 211.3 cm /Photo Do Q \
         0.9 0.4 0.1 rg 333 60 m 420 190 560 20 540 170 c 500 100 400 40 333 60 c f"
    );
    sample.add_page(
        595,
        842,
        &format!("/XObject << /Photo {photo} 0 R >>"),
        &content,
    );
    sample.document()
}
