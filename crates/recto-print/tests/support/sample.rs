use recto_document::Document;
use std::fmt::Write;

pub const TEXT_FONT: &str =
    "/Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >>";

pub struct Sample {
    objects: Vec<Vec<u8>>,
    pages: Vec<usize>,
    catalog: String,
    tree: String,
}

impl Default for Sample {
    fn default() -> Self {
        Self::new()
    }
}

impl Sample {
    pub fn new() -> Self {
        Self {
            objects: vec![Vec::new(), Vec::new()],
            pages: Vec::new(),
            catalog: String::new(),
            tree: String::new(),
        }
    }

    pub fn with_catalog(mut self, entries: &str) -> Self {
        self.catalog = entries.to_owned();
        self
    }

    pub fn with_tree(mut self, entries: &str) -> Self {
        self.tree = entries.to_owned();
        self
    }

    pub fn add(&mut self, object: impl Into<Vec<u8>>) -> usize {
        self.objects.push(object.into());
        self.objects.len()
    }

    pub fn add_stream(&mut self, entries: &str, data: &[u8]) -> usize {
        let mut object = format!("<< {entries} /Length {} >>\nstream\n", data.len()).into_bytes();
        object.extend_from_slice(data);
        object.extend_from_slice(b"\nendstream");
        self.add(object)
    }

    pub fn add_page(&mut self, entries: &str) {
        let page = self.add(format!("<< /Type /Page /Parent 2 0 R {entries} >>"));
        self.pages.push(page);
    }

    pub fn add_drawn_page(&mut self, boxes: &str, resources: &str, content: &str) {
        let content = self.add_stream("", content.as_bytes());
        self.add_page(&format!(
            "{boxes} /Resources << {TEXT_FONT} {resources} >> /Contents {content} 0 R"
        ));
    }

    pub fn bytes(mut self) -> Vec<u8> {
        let mut kids = String::new();
        for page in &self.pages {
            let _ = write!(kids, "{page} 0 R ");
        }
        self.objects[0] =
            format!("<< /Type /Catalog /Pages 2 0 R {} >>", self.catalog).into_bytes();
        self.objects[1] = format!(
            "<< /Type /Pages /Kids [{kids}] /Count {} {} >>",
            self.pages.len(),
            self.tree
        )
        .into_bytes();
        let mut file = b"%PDF-1.7\n".to_vec();
        let mut table = format!("xref\n0 {}\n0000000000 65535 f \n", self.objects.len() + 1);
        for (index, object) in self.objects.iter().enumerate() {
            let _ = writeln!(table, "{:010} 00000 n ", file.len());
            file.extend_from_slice(format!("{} 0 obj\n", index + 1).as_bytes());
            file.extend_from_slice(object);
            file.extend_from_slice(b"\nendobj\n");
        }
        let start = file.len();
        let _ = write!(
            table,
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{start}\n%%EOF\n",
            self.objects.len() + 1
        );
        file.extend_from_slice(table.as_bytes());
        file
    }

    pub fn document(self) -> Document {
        Document::from_bytes(self.bytes(), None).expect("the sample opens")
    }
}

pub fn marked_content(left: f64, bottom: f64, width: f64, height: f64, label: &str) -> String {
    let edge = width.min(height);
    let line = edge / 60.0;
    format!(
        "q {line} w 0.1 0.2 0.7 RG {} {} {} {} re S Q\n\
         q 0.85 0.1 0.1 rg {} {} {} {} re f Q\n\
         q 0.1 0.6 0.2 rg {} {} {} {} re f Q\n\
         BT /F1 {} Tf {} {} Td ({label}) Tj ET\n",
        left + edge * 0.05,
        bottom + edge * 0.05,
        width - edge * 0.1,
        height - edge * 0.1,
        left + edge * 0.1,
        bottom + height - edge * 0.25,
        edge * 0.15,
        edge * 0.15,
        left + width - edge * 0.2,
        bottom + edge * 0.1,
        edge * 0.1,
        edge * 0.05,
        edge * 0.12,
        left + edge * 0.15,
        bottom + height * 0.5,
    )
}

pub fn shapes_and_turns() -> Sample {
    let mut sample = Sample::new();
    let pages = [
        (
            "/MediaBox [0 0 595.28 841.89]",
            [0.0, 0.0, 595.28, 841.89],
            "A4",
        ),
        (
            "/MediaBox [0 0 595.28 841.89] /Rotate 90",
            [0.0, 0.0, 595.28, 841.89],
            "turn 90",
        ),
        (
            "/MediaBox [0 0 595.28 841.89] /Rotate 180",
            [0.0, 0.0, 595.28, 841.89],
            "turn 180",
        ),
        (
            "/MediaBox [0 0 595.28 841.89] /Rotate 270",
            [0.0, 0.0, 595.28, 841.89],
            "turn 270",
        ),
        (
            "/MediaBox [0 0 841.89 595.28]",
            [0.0, 0.0, 841.89, 595.28],
            "landscape",
        ),
        (
            "/MediaBox [-50 -80 700 900] /CropBox [30 40 530 640]",
            [30.0, 40.0, 500.0, 600.0],
            "cropped",
        ),
        (
            "/MediaBox [-50 -80 700 900] /CropBox [30 40 530 640] /Rotate 90",
            [30.0, 40.0, 500.0, 600.0],
            "crop turn",
        ),
        (
            "/MediaBox [0 0 243.78 153.07]",
            [0.0, 0.0, 243.78, 153.07],
            "card",
        ),
        (
            "/MediaBox [0 0 2384 3370]",
            [0.0, 0.0, 2384.0, 3370.0],
            "A0",
        ),
        (
            "/MediaBox [0 0 1200 200]",
            [0.0, 0.0, 1200.0, 200.0],
            "banner",
        ),
        (
            "/MediaBox [0 0 300 300]",
            [0.0, 0.0, 300.0, 300.0],
            "square",
        ),
        (
            "/MediaBox [0 0 297.64 420.94] /UserUnit 2",
            [0.0, 0.0, 297.64, 420.94],
            "unit 2",
        ),
    ];
    for (boxes, [left, bottom, width, height], label) in pages {
        sample.add_drawn_page(
            boxes,
            "",
            &marked_content(left, bottom, width, height, label),
        );
    }
    sample
}

pub fn annotated() -> Sample {
    let mut sample = Sample::new();
    let form = |sample: &mut Sample, entries: &str, content: &str| {
        sample.add_stream(
            &format!("/Type /XObject /Subtype /Form {entries}"),
            content.as_bytes(),
        )
    };
    let multiply = "/Resources << /ExtGState << /G << /BM /Multiply >> >> >>";
    let highlight = form(
        &mut sample,
        &format!("/BBox [0 0 200 30] {multiply}"),
        "/G gs 1 1 0 rg 0 0 200 30 re f",
    );
    let value = form(
        &mut sample,
        &format!("/BBox [0 0 200 24] /Resources << {TEXT_FONT} >>"),
        "BT /F1 16 Tf 4 6 Td (Filled in) Tj ET",
    );
    let turned = form(
        &mut sample,
        "/BBox [0 0 40 100] /Matrix [0 1 -1 0 0 0]",
        "0 0.5 1 rg 0 0 40 100 re f 1 0 0 rg 0 0 10 10 re f",
    );
    let square = form(&mut sample, "/BBox [0 0 50 50]", "0.6 g 0 0 50 50 re f");
    let plain = sample.add_stream("/BBox [0 0 50 50]", b"0.9 0.3 0.6 rg 0 0 50 50 re f");
    let checked = form(
        &mut sample,
        "/BBox [0 0 20 20]",
        "4 w 2 10 m 8 2 l 18 18 l S",
    );
    let empty = form(&mut sample, "/BBox [0 0 20 20]", "");
    let annotations = [
        format!("/Subtype /Highlight /Rect [50 700 250 730] /AP << /N {highlight} 0 R >>"),
        format!("/Subtype /Widget /FT /Tx /Rect [50 600 250 624] /AP << /N {value} 0 R >>"),
        format!("/Subtype /Stamp /F 4 /Rect [300 600 400 640] /AP << /N {turned} 0 R >>"),
        format!("/Subtype /Square /F 2 /Rect [300 500 350 550] /AP << /N {square} 0 R >>"),
        format!("/Subtype /Popup /Rect [400 500 450 550] /AP << /N {square} 0 R >>"),
        format!(
            "/Subtype /Widget /FT /Btn /Ff 65536 /Rect [450 700 500 750] \
             /AP << /N {square} 0 R >>"
        ),
        format!("/Subtype /Square /Rect [300 400 350 450] /AP << /N {plain} 0 R >>"),
        format!(
            "/Subtype /Widget /FT /Btn /AS /Yes /Rect [50 500 70 520] \
             /AP << /N << /Yes {checked} 0 R /Off {empty} 0 R >> >>"
        ),
        format!("/Subtype /Square /Rect [100 100 100 100] /AP << /N {square} 0 R >>"),
        "/Subtype /Link /Rect [100 100 200 200] /Border [0 0 5]".to_owned(),
    ];
    let numbers: Vec<_> = annotations
        .iter()
        .map(|entries| {
            format!(
                "{} 0 R",
                sample.add(format!("<< /Type /Annot {entries} >>"))
            )
        })
        .collect();
    let content = marked_content(0.0, 0.0, 595.28, 841.89, "Annotated")
        + "BT /F1 24 Tf 55 706 Td (marked words) Tj ET";
    let content = sample.add_stream("", content.as_bytes());
    for rotation in [0, 90] {
        sample.add_page(&format!(
            "/MediaBox [0 0 595.28 841.89] /Rotate {rotation} /Annots [{}] \
             /Resources << {TEXT_FONT} >> /Contents {content} 0 R",
            numbers.join(" ")
        ));
    }
    sample
}

pub fn unusual_structure() -> Sample {
    let mut sample = Sample::new();
    let nested = sample.add_stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 300 60]",
        b"BT /F1 30 Tf 10 20 Td (uses page font) Tj ET",
    );
    let tiles = sample.add_stream(
        "/Type /Pattern /PatternType 1 /PaintType 1 /TilingType 1 /BBox [0 0 20 20] \
         /XStep 20 /YStep 20 /Matrix [1 0 0 1 5 5] /Resources << >>",
        b"0.9 0.5 0 rg 0 0 10 10 re f 0 0.5 0.9 rg 10 10 10 10 re f",
    );
    let shown = sample.add("<< /Type /OCG /Name (Shown) >>");
    let hidden = sample.add("<< /Type /OCG /Name (Hidden) >>");
    let image = sample.add_stream(
        "/Type /XObject /Subtype /Image /Width 2 /Height 2 /ColorSpace /DeviceRGB \
         /BitsPerComponent 8 /Filter /ASCIIHexDecode",
        b"FF0000 00FF00 0000FF FFFF00>",
    );
    let first = sample.add_stream("", b"q 1 0 0 1 50 700 cm /N1 Do Q q /Pattern cs /T1");
    let second = sample.add_stream("", b"scn 50 400 200 200 re f Q");
    let third = sample.add_stream(
        "",
        b"/OC /L1 BDC 0 0.6 0 rg 300 400 100 100 re f EMC \
          /OC /L2 BDC 1 0 0 rg 420 400 100 100 re f EMC \
          q 100 0 0 100 300 550 cm /I1 Do Q \
          q 1 0 0 1 300 200 cm /L1 Do Q q 1 0 0 1 300 100 cm /L2 Do Q",
    );
    let both = sample.add(format!(
        "<< /Type /OCMD /OCGs [{shown} 0 R {hidden} 0 R] /P /AllOn >>"
    ));
    let layered = sample.add_stream(
        &format!(
            "/Type /XObject /Subtype /Form /BBox [0 0 200 60] \
             /Resources << /Properties << /B {both} 0 R /S {shown} 0 R >> >>"
        ),
        b"/OC /B BDC 1 0 0 rg 0 0 50 50 re f EMC /OC /S BDC 0 0 1 rg 60 0 50 50 re f EMC",
    );
    let concealed = sample.add_stream(
        &format!("/Type /XObject /Subtype /Form /BBox [0 0 50 50] /OC {hidden} 0 R"),
        b"1 0 0 rg 0 0 50 50 re f",
    );
    let resources = sample.add(format!(
        "<< {TEXT_FONT} /XObject << /N1 {nested} 0 R /I1 {image} 0 R /L1 {layered} 0 R \
         /L2 {concealed} 0 R >> \
         /Pattern << /T1 {tiles} 0 R >> \
         /Properties << /L1 {shown} 0 R /L2 {hidden} 0 R >> >>"
    ));
    sample.add_page(&format!("/Contents [{first} 0 R {second} 0 R {third} 0 R]"));
    sample.add_page("");
    sample
        .with_tree(&format!(
            "/MediaBox [0 0 595.28 841.89] /Resources {resources} 0 R"
        ))
        .with_catalog(&format!(
            "/OCProperties << /OCGs [{shown} 0 R {hidden} 0 R] \
             /D << /Order [{shown} 0 R {hidden} 0 R] /OFF [{hidden} 0 R] >> >>"
        ))
}
