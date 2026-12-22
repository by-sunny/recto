pub struct Objects(Vec<Vec<u8>>);

impl Objects {
    pub fn starting_with_catalog(entries: &str) -> Self {
        Self(vec![
            format!("<< /Type /Catalog /Pages 2 0 R {entries} >>").into_bytes(),
            Vec::new(),
        ])
    }

    pub fn next_number(&self) -> usize {
        self.0.len() + 1
    }

    pub fn add(&mut self, body: impl Into<Vec<u8>>) -> usize {
        self.0.push(body.into());
        self.0.len()
    }

    pub fn add_stream(&mut self, entries: &str, data: &[u8]) -> usize {
        let mut body = format!("<< {entries} /Length {} >>\nstream\n", data.len()).into_bytes();
        body.extend_from_slice(data);
        body.extend_from_slice(b"\nendstream");
        self.add(body)
    }

    pub fn finish(mut self, pages: &[usize]) -> Vec<u8> {
        let kids: Vec<String> = pages.iter().map(|page| format!("{page} 0 R")).collect();
        self.0[1] = format!(
            "<< /Type /Pages /Count {} /Kids [{}] >>",
            pages.len(),
            kids.join(" ")
        )
        .into_bytes();
        self.with_table("")
    }

    pub fn with_table(self, trailer_entries: &str) -> Vec<u8> {
        let mut file = b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec();
        let mut offsets = Vec::new();
        for (index, body) in self.0.iter().enumerate() {
            offsets.push(file.len());
            file.extend_from_slice(format!("{} 0 obj\n", index + 1).as_bytes());
            file.extend_from_slice(body);
            file.extend_from_slice(b"\nendobj\n");
        }
        let start = file.len();
        let count = self.0.len() + 1;
        file.extend_from_slice(format!("xref\n0 {count}\n0000000000 65535 f \n").as_bytes());
        for offset in offsets {
            file.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
        }
        file.extend_from_slice(
            format!(
                "trailer\n<< /Size {count} /Root 1 0 R /ID [<00112233445566778899AABBCCDDEEFF> <00112233445566778899AABBCCDDEEFF>] {trailer_entries} >>\nstartxref\n{start}\n%%EOF\n"
            )
            .as_bytes(),
        );
        file
    }
}

pub struct PageShape {
    pub rotation: u32,
    pub media_box: [f64; 4],
    pub crop_box: Option<[f64; 4]>,
}

impl PageShape {
    pub const PLAIN: Self = Self {
        rotation: 0,
        media_box: [0.0, 0.0, 420.0, 300.0],
        crop_box: None,
    };

    pub fn rotated(rotation: u32) -> Self {
        Self {
            rotation,
            media_box: [-50.0, 20.0, 450.0, 420.0],
            crop_box: Some([30.0, 60.0, 400.0, 340.0]),
        }
    }

    fn visible(&self) -> [f64; 4] {
        self.crop_box.unwrap_or(self.media_box)
    }

    pub fn upright_matrix(&self) -> [f64; 6] {
        let [left, bottom, right, top] = self.visible();
        match self.rotation {
            90 => [0.0, 1.0, -1.0, 0.0, right, bottom],
            180 => [-1.0, 0.0, 0.0, -1.0, right, top],
            270 => [0.0, -1.0, 1.0, 0.0, left, top],
            _ => [1.0, 0.0, 0.0, 1.0, left, bottom],
        }
    }

    pub fn visible_size(&self) -> (f64, f64) {
        let [left, bottom, right, top] = self.visible();
        match self.rotation {
            90 | 270 => (top - bottom, right - left),
            _ => (right - left, top - bottom),
        }
    }

    pub fn to_user_space(&self, [left, top, right, bottom]: [f64; 4]) -> [f64; 4] {
        let height = self.visible_size().1;
        let [a, b, c, d, e, f] = self.upright_matrix();
        let map = |x: f64, y: f64| (a * x + c * (height - y) + e, b * x + d * (height - y) + f);
        let (first, second) = (map(left, bottom), map(right, top));
        [
            first.0.min(second.0),
            first.1.min(second.1),
            first.0.max(second.0),
            first.1.max(second.1),
        ]
    }

    fn entries(&self) -> String {
        let rectangle = |[a, b, c, d]: [f64; 4]| format!("[{a} {b} {c} {d}]");
        let crop_box = self
            .crop_box
            .map(|crop_box| format!("/CropBox {}", rectangle(crop_box)))
            .unwrap_or_default();
        format!(
            "/MediaBox {} {crop_box} /Rotate {}",
            rectangle(self.media_box),
            self.rotation
        )
    }
}

pub const TEXT_LINES: [(f32, &str); 3] = [
    (60.0, "The quick brown fox jumps over the lazy dog."),
    (84.0, "Pack my box with five dozen liquor jugs."),
    (108.0, "How vexingly quick daft zebras jump!"),
];
pub const TEXT_LEFT: f32 = 30.0;
pub const TEXT_SIZE: f32 = 14.0;

fn page_content(shape: &PageShape, title: &str) -> String {
    let (width, height) = shape.visible_size();
    let matrix = shape
        .upright_matrix()
        .map(|number| number.to_string())
        .join(" ");
    let mut content = format!(
        "q {matrix} cm 0.6 G 1 w 5 5 {} {} re S\nBT /F1 11 Tf 12 {} Td ({title}) Tj ET\n",
        width - 10.0,
        height - 10.0,
        height - 22.0
    );
    for (baseline, line) in TEXT_LINES {
        content.push_str(&format!(
            "BT /F1 {TEXT_SIZE} Tf {TEXT_LEFT} {} Td ({line}) Tj ET\n",
            height - f64::from(baseline)
        ));
    }
    content.push('Q');
    content
}

pub fn add_page(objects: &mut Objects, shape: &PageShape, title: &str, extra: &str) -> usize {
    let content = objects.add_stream("", page_content(shape, title).as_bytes());
    objects.add(format!(
        "<< /Type /Page /Parent 2 0 R {} /Contents {content} 0 R /Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >> >> >> {extra} >>",
        shape.entries()
    ))
}

pub fn four_rotations() -> Vec<u8> {
    let mut objects = Objects::starting_with_catalog("");
    let mut pages = vec![add_page(&mut objects, &PageShape::PLAIN, "plain", "")];
    for rotation in [90, 180, 270] {
        let title = format!("rotated by {rotation}");
        pages.push(add_page(
            &mut objects,
            &PageShape::rotated(rotation),
            &title,
            "",
        ));
    }
    objects.finish(&pages)
}

pub fn annotated() -> Vec<u8> {
    let mut objects = Objects::starting_with_catalog("");
    let first = objects.next_number();
    let highlight = objects.add("<< /Type /Annot /Subtype /Highlight /Rect [28 236 200 254] /QuadPoints [28 254 200 254 28 236 200 236] /C [0.4 1 0.4] /CA 0.8 /Contents (Existing remark) /T (Someone) /M (D:20240229123456Z) /F 4 >>");
    let popup = objects.next_number() + 1;
    let note = objects.add(format!("<< /Type /Annot /Subtype /Text /Rect [300 200 324 224] /Contents <FEFF014100F3> /Popup {popup} 0 R /Name /Help /F 28 >>"));
    let popup = objects.add(format!(
        "<< /Type /Annot /Subtype /Popup /Rect [320 100 400 180] /Parent {note} 0 R >>"
    ));
    let reply = objects.add(format!("<< /Type /Annot /Subtype /Text /Rect [300 200 324 224] /Contents (A reply) /IRT {note} 0 R /F 4 >>"));
    let circle_look = objects.add_stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 40 40]",
        b"1 0 0 RG 2 w 5 5 30 30 re S",
    );
    let circle = objects.add(format!("<< /Type /Annot /Subtype /Circle /Rect [240 40 280 80] /C [1 0 0] /AP << /N {circle_look} 0 R >> /F 4 /Secret (keep me) >>"));
    let ink = objects.add("<< /Type /Annot /Subtype /Ink /Rect [30 30 130 90] /InkList [[35 35 60 80 90 40 125 85]] /C [0 0 1] /BS << /W 3 >> /F 4 >>");
    let locked = objects.add("<< /Type /Annot /Subtype /FreeText /Rect [150 30 230 60] /DA (/Helv 11 Tf 1 0 0 rg) /Contents (Locked text) /F 132 >>");
    let link = objects.add("<< /Type /Annot /Subtype /Link /Rect [30 180 90 200] /A << /S /URI /URI (https://example.org/) >> >>");
    let list = objects.add(format!(
        "[{highlight} 0 R {note} 0 R {popup} 0 R {reply} 0 R {circle} 0 R {ink} 0 R {locked} 0 R {link} 0 R << /Type /Annot /Subtype /Underline /Rect [28 212 180 230] /QuadPoints [28 230 180 230 28 212 180 212] /C [1 0 0] /F 4 >>]"
    ));
    let page = add_page(
        &mut objects,
        &PageShape::PLAIN,
        "existing annotations",
        &format!("/Annots {list} 0 R"),
    );
    assert_eq!(first, 3);
    objects.finish(&[page])
}

pub struct FormOptions {
    pub shape: PageShape,
    pub form_entries: &'static str,
    pub with_appearances: bool,
}

impl Default for FormOptions {
    fn default() -> Self {
        Self {
            shape: PageShape {
                media_box: [0.0, 0.0, 420.0, 420.0],
                ..PageShape::PLAIN
            },
            form_entries: "",
            with_appearances: true,
        }
    }
}

pub fn form(options: &FormOptions) -> Vec<u8> {
    let mut objects = Objects::starting_with_catalog("/AcroForm 3 0 R");
    let form = objects.add("");
    let helvetica = objects
        .add("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>");
    let times = objects.add("<< /Type /Font /Subtype /Type1 /BaseFont /Times-Roman /Encoding << /Type /Encoding /BaseEncoding /WinAnsiEncoding >> >>");
    let symbols = objects.add("<< /Type /Font /Subtype /Type1 /BaseFont /ZapfDingbats >>");

    let rotation = options.shape.rotation;
    let place = |area: [f64; 4]| {
        let area = options
            .shape
            .to_user_space(area)
            .map(|number| number.to_string())
            .join(" ");
        format!("/Type /Annot /Subtype /Widget /F 4 /Rect [{area}]")
    };
    let look = format!("/R {rotation} /BC [0.2 0.2 0.6] /BG [0.93 0.95 1]");
    let mut fields = Vec::new();
    let mut widgets = Vec::new();

    let person = objects.next_number();
    let (first_name, city) = (person + 1, person + 2);
    objects.add(format!(
        "<< /T (person) /FT /Tx /DA (/Helv 0 Tf 0 0 0.6 rg) /Q 1 /Kids [{first_name} 0 R {city} 0 R] >>"
    ));
    objects.add(format!(
        "<< {} /Parent {person} 0 R /T (name) /TU (Full name) /Ff 2 /MK << {look} >> >>",
        place([100.0, 130.0, 300.0, 152.0])
    ));
    objects.add(format!(
        "<< {} /Parent {person} 0 R /T (city) /V (Wien) /Q 2 /DA (/TiRo 12 Tf 0.6 0 0 rg) /MK << {look} >> /BS << /W 1 /S /B >> >>",
        place([310.0, 130.0, 400.0, 152.0])
    ));
    fields.push(person);
    widgets.extend([first_name, city]);

    let remarks = objects.add(format!(
        "<< {} /FT /Tx /T (remarks) /Ff 4096 /DA (/Helv 10 Tf 0 g) /MK << {look} >> /BS << /W 1 /S /D >> >>",
        place([20.0, 160.0, 200.0, 220.0])
    ));
    let account = objects.add(format!(
        "<< {} /FT /Tx /T (account) /Ff 16777216 /MaxLen 10 /DA (/Helv 0 Tf 0 g) /MK << {look} >> >>",
        place([210.0, 160.0, 400.0, 182.0])
    ));
    let total = objects.add(format!(
        "<< {} /FT /Tx /T (total) /Ff 1 /V (0) /DA (/Helv 10 Tf 0 g) /MK << {look} >> /AA << /C << /S /JavaScript /JS (AFSimple_Calculate) >> >> >>",
        place([210.0, 190.0, 300.0, 210.0])
    ));
    fields.extend([remarks, account, total]);
    widgets.extend([remarks, account, total]);

    let on = objects.add_stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 16 16]",
        b"0 0.5 0 RG 2 w 3 8 m 7 3 l 13 13 l S 0 G 1 w 0.5 0.5 15 15 re S",
    );
    let off = objects.add_stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 16 16]",
        b"0 G 1 w 0.5 0.5 15 15 re S",
    );
    let toggle_look = |state: &str| {
        if options.with_appearances {
            format!("/AP << /N << /{state} {on} 0 R /Off {off} 0 R >> >> /AS /Off")
        } else {
            String::new()
        }
    };
    let agree = objects.add(format!(
        "<< {} /FT /Btn /T (agree) {} /MK << {look} /CA (4) >> >>",
        place([20.0, 230.0, 36.0, 246.0]),
        toggle_look("Yes")
    ));
    fields.push(agree);
    widgets.push(agree);

    let color = objects.next_number();
    objects.add(format!(
        "<< /FT /Btn /T (color) /Ff 49152 /Opt [(red) (green) (blue)] /Kids [{} 0 R {} 0 R {} 0 R] >>",
        color + 1,
        color + 2,
        color + 3
    ));
    for index in 0..3 {
        let left = 60.0 + f64::from(index) * 30.0;
        let widget = objects.add(format!(
            "<< {} /Parent {color} 0 R {} /MK << {look} /CA (l) >> >>",
            place([left, 230.0, left + 16.0, 246.0]),
            toggle_look(&index.to_string())
        ));
        widgets.push(widget);
    }
    fields.push(color);

    let country = objects.add(format!(
        "<< {} /FT /Ch /T (country) /Ff 393216 /Opt [[(at) <FEFF00D6007300740065007200720065006900630068>] [(pl) (Polska)] (Schweiz)] /V (pl) /DA (/Helv 11 Tf 0 g) /MK << {look} >> >>",
        place([20.0, 256.0, 160.0, 276.0])
    ));
    let languages = objects.add(format!(
        "<< {} /FT /Ch /T (languages) /Ff 2097152 /Opt [(Deutsch) (English) (Polski) (T\\374rk\\347e) (Italiano)] /DA (/Helv 10 Tf 0 g) /MK << {look} >> >>",
        place([210.0, 220.0, 330.0, 270.0])
    ));
    let send = objects.add(format!(
        "<< {} /FT /Btn /T (send) /Ff 65536 /DA (/Helv 11 Tf 0 g) /MK << {look} /CA (Send) >> >>",
        place([340.0, 220.0, 400.0, 245.0])
    ));
    let signature = objects.add(format!(
        "<< {} /FT /Sig /T (signature) >>",
        place([340.0, 250.0, 400.0, 270.0])
    ));
    fields.extend([country, languages, send, signature]);
    widgets.extend([country, languages, send, signature]);

    let list = |numbers: &[usize]| {
        numbers
            .iter()
            .map(|number| format!("{number} 0 R"))
            .collect::<Vec<_>>()
            .join(" ")
    };
    objects.0[form - 1] = format!(
        "<< /Fields [{}] /DA (/Helv 0 Tf 0 g) /DR << /Font << /Helv {helvetica} 0 R /TiRo {times} 0 R /ZaDb {symbols} 0 R >> >> /CO [{total} 0 R] {} >>",
        list(&fields),
        options.form_entries
    )
    .into_bytes();
    let page = add_page(
        &mut objects,
        &options.shape,
        "form",
        &format!("/Annots [{}]", list(&widgets)),
    );
    objects.finish(&[page])
}
