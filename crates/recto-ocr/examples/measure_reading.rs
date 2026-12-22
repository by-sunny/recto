#[path = "../tests/support/mod.rs"]
mod support;

use recto_document::{Document, PagePoint};
use recto_ocr::{Models, Picture, Recognizer, Request};
use recto_text::{LineBreaks, TextLayer, TextLayers, TextQuad};
use std::path::Path;
use std::sync::Arc;
use support::passages::{FORMULAS, LANGUAGES, NOTES};
use support::pictures::Raster;
use support::*;

const DOTS_PER_INCH: f32 = 170.0;
const SCANNED_AT: f32 = 200.0;
const GRID: [f32; 3] = [0.7, 0.8, 0.95];

type Change = fn(Raster) -> Raster;

struct Case {
    name: String,
    change: Change,
    quarters: usize,
}

struct Cases {
    book: Book,
    list: Vec<Case>,
}

impl Cases {
    fn add(&mut self, name: impl Into<String>, sheet: Sheet) {
        self.add_changed(name, sheet, |raster| raster, 0);
    }

    fn add_changed(
        &mut self,
        name: impl Into<String>,
        sheet: Sheet,
        change: Change,
        quarters: usize,
    ) {
        self.book.add(sheet);
        self.list.push(Case {
            name: name.into(),
            change,
            quarters,
        });
    }

    fn passage(&mut self, text: &str, kinds: &[(&str, f32)]) -> Sheet {
        let mut sheet = Sheet::new(A4);
        let mut y = 60.0;
        for (font, size) in kinds {
            let hand = black(font, *size);
            y = sheet.write_paragraph(&mut self.book, &hand, (60.0, y), 470.0, text) + 14.0;
        }
        sheet
    }

    fn add_languages(&mut self) {
        let kinds = [
            ("Sans", 11.0),
            ("Serif", 11.0),
            ("Mono", 9.0),
            ("Sans", 8.0),
            ("Serif", 16.0),
        ];
        for (language, text) in LANGUAGES {
            let sheet = self.passage(text, &kinds);
            self.add(language, sheet);
        }
    }

    fn add_poor_scans(&mut self) {
        let changes: [(&str, Change); 6] = [
            ("noise", |raster| raster.noisy(60.0, 7)),
            ("blurred", |raster| raster.blurred()),
            ("100 dpi", |raster| raster.shrunk(2)),
            ("67 dpi", |raster| raster.shrunk(3)),
            ("faded paper", |raster| raster.faded()),
            ("faded, noise, 100 dpi", |raster| {
                raster.faded().noisy(40.0, 3).shrunk(2)
            }),
        ];
        let kinds = [("Sans", 11.0), ("Serif", 11.0)];
        for (name, change) in changes {
            let sheet = self.passage(LANGUAGES[0].1, &kinds);
            self.add_changed(format!("German, {name}"), sheet, change, 0);
        }
        for quarters in 1..4 {
            let sheet = self.passage(LANGUAGES[0].1, &kinds);
            let name = format!("German, turned {}", quarters * 90);
            self.add_changed(name, sheet, |raster| raster, quarters);
        }
        for degrees in [2.0_f32, 7.0, -15.0] {
            let mut sheet = Sheet::new(A4);
            let lines = self.book.font("Sans").wrapped(LANGUAGES[0].1, 11.0, 380.0);
            let (sine, cosine) = degrees.to_radians().sin_cos();
            for (index, line) in lines.iter().enumerate() {
                let hand = Hand {
                    degrees,
                    ..black("Sans", 11.0)
                };
                let down = index as f32 * 16.0;
                let (x, y) = (90.0 - down * sine, 200.0 + down * cosine);
                sheet.write(&mut self.book, &hand, x, y, line);
            }
            self.add(format!("German, tilted {degrees} degrees"), sheet);
        }
    }

    fn add_layouts(&mut self) {
        let mut columns = Sheet::new(A4);
        for (x, language) in [(50.0, 0), (310.0, 1)] {
            let text = LANGUAGES[language].1;
            let hand = black("Serif", 10.0);
            columns.write_paragraph(&mut self.book, &hand, (x, 80.0), 235.0, text);
        }
        self.add("two columns", columns);

        let mut table = Sheet::new(A4);
        for row in 0..12 {
            let y = 100.0 + 22.0 * row as f32;
            let cells = if row == 0 {
                ["Jahr", "Menge in t", "Anteil in %", "Preis"].map(str::to_owned)
            } else {
                [
                    format!("{}", 2010 + row),
                    format!("{}", 41_072 + row * 377),
                    format!("{},{}", 3 + row, row % 10),
                    format!("{} €", row * 13),
                ]
            };
            for (column, cell) in cells.iter().enumerate() {
                let x = 70.0 + 110.0 * column as f32;
                table.write(&mut self.book, &black("Sans", 10.0), x, y, cell);
            }
            table.draw_line(BLACK, 0.7, &[(62.0, y + 7.0), (500.0, y + 7.0)]);
        }
        for column in 0..5 {
            let x = 62.0 + 109.5 * column as f32;
            table.draw_line(BLACK, 0.7, &[(x, 85.0), (x, 349.0)]);
        }
        self.add("table", table);

        let mut formulas = Sheet::new(A4);
        for (index, formula) in FORMULAS.iter().enumerate() {
            let y = 100.0 + 26.0 * index as f32;
            for (x, font) in [(70.0, "Sans"), (320.0, "Serif")] {
                formulas.write(&mut self.book, &black(font, 12.0), x, y, formula);
            }
        }
        self.add("formulas", formulas);
    }

    fn add_colors(&mut self) {
        let colors = [
            ("white on dark blue", [0.05, 0.1, 0.3], WHITE),
            ("yellow on black", BLACK, [1.0, 0.9, 0.2]),
            ("grey on grey", [0.85; 3], [0.5; 3]),
            ("red on white", WHITE, [0.8, 0.1, 0.1]),
        ];
        for (name, paper, color) in colors {
            let mut sheet = Sheet::new(A4);
            sheet.fill(paper, 0.0, 0.0, A4.0, A4.1);
            let hand = Hand {
                color,
                ..black("Sans", 11.0)
            };
            let text = LANGUAGES[0].1;
            sheet.write_paragraph(&mut self.book, &hand, (60.0, 80.0), 470.0, text);
            self.add(name, sheet);
        }
    }

    fn add_handwriting(&mut self, font: &str, is_on_graph_paper: bool) {
        let mut sheet = Sheet::new(A4);
        if is_on_graph_paper {
            for step in 0..60 {
                let at = step as f32 * 14.17;
                sheet.draw_line(GRID, 0.5, &[(at, 0.0), (at, A4.1)]);
                sheet.draw_line(GRID, 0.5, &[(0.0, at), (A4.0, at)]);
            }
        }
        for (index, note) in NOTES.iter().enumerate() {
            let hand = Hand {
                font,
                size: 16.0,
                color: [[0.1, 0.2, 0.7], [0.7, 0.1, 0.1], [0.1, 0.5, 0.2]][index % 3],
                degrees: [0.0, 1.5, -2.0][index % 3],
            };
            let x = 60.0 + 20.0 * (index % 2) as f32;
            let y = 80.0 + 34.0 * index as f32;
            sheet.write(&mut self.book, &hand, x, y, note);
        }
        for (index, formula) in FORMULAS.iter().enumerate() {
            let x = 60.0 + 270.0 * (index % 2) as f32;
            let y = 510.0 + 34.0 * (index / 2) as f32;
            sheet.write(&mut self.book, &black(font, 16.0), x, y, formula);
        }
        let paper = if is_on_graph_paper {
            " on graph paper"
        } else {
            ""
        };
        self.add(format!("{font}{paper}"), sheet);
    }
}

fn black(font: &str, size: f32) -> Hand<'_> {
    Hand {
        font,
        size,
        color: BLACK,
        degrees: 0.0,
    }
}

fn plain(text: &str) -> Vec<char> {
    let text: String = text
        .chars()
        .map(|character| match character {
            '’' | '‘' | '′' | '´' | '`' => '\'',
            '“' | '”' | '„' | '«' | '»' => '"',
            '–' | '—' | '−' => '-',
            '⋅' | '•' | '∙' => '·',
            _ => character,
        })
        .collect();
    let words: Vec<&str> = text.split_whitespace().collect();
    words.join(" ").chars().collect()
}

struct Alignment {
    errors: usize,
    equal: Vec<(usize, usize)>,
}

fn align(truth: &[char], read: &[char]) -> Alignment {
    let mut costs = vec![vec![0; read.len() + 1]; truth.len() + 1];
    for i in 0..=truth.len() {
        for j in 0..=read.len() {
            costs[i][j] = match (i, j) {
                (0, _) => j,
                (_, 0) => i,
                _ => {
                    let differs = usize::from(truth[i - 1] != read[j - 1]);
                    (costs[i - 1][j - 1] + differs)
                        .min(costs[i - 1][j] + 1)
                        .min(costs[i][j - 1] + 1)
                }
            };
        }
    }
    let (mut i, mut j) = (truth.len(), read.len());
    let mut equal = Vec::new();
    while i > 0 && j > 0 {
        let differs = usize::from(truth[i - 1] != read[j - 1]);
        if costs[i][j] == costs[i - 1][j - 1] + differs {
            if differs == 0 {
                equal.push((i - 1, j - 1));
            }
            (i, j) = (i - 1, j - 1);
        } else if costs[i][j] == costs[i - 1][j] + 1 {
            i -= 1;
        } else {
            j -= 1;
        }
    }
    Alignment {
        errors: costs[truth.len()][read.len()],
        equal,
    }
}

struct TrueLine {
    text: String,
    from: PagePoint,
    along: (f32, f32),
    length: f32,
    height: f32,
    middles: Vec<f32>,
}

impl TrueLine {
    fn place(&self, point: PagePoint) -> (f32, f32) {
        let (x, y) = (point.x - self.from.x, point.y - self.from.y);
        (
            x * self.along.0 + y * self.along.1,
            y * self.along.0 - x * self.along.1,
        )
    }

    fn holds(&self, point: PagePoint) -> bool {
        let (along, down) = self.place(point);
        (-6.0..self.length + 6.0).contains(&along) && (0.0..self.height).contains(&down)
    }
}

fn turned(quad: TextQuad, quarters: usize) -> TextQuad {
    let turn = |point: PagePoint| {
        let (x, y) = match quarters {
            1 => (A4.1 - point.y, point.x),
            2 => (A4.0 - point.x, A4.1 - point.y),
            3 => (point.y, A4.0 - point.x),
            _ => (point.x, point.y),
        };
        PagePoint { x, y }
    };
    TextQuad {
        top_start: turn(quad.top_start),
        top_end: turn(quad.top_end),
        bottom_end: turn(quad.bottom_end),
        bottom_start: turn(quad.bottom_start),
    }
}

fn middle_of(quad: &TextQuad) -> PagePoint {
    PagePoint {
        x: (quad.top_start.x + quad.bottom_end.x) / 2.0,
        y: (quad.top_start.y + quad.bottom_end.y) / 2.0,
    }
}

fn letter(layer: &TextLayer, index: usize) -> char {
    let text = layer.text_in(index..index + 1, LineBreaks::KeepLines);
    text.chars().next().unwrap_or(' ')
}

fn true_lines(layer: &TextLayer, quarters: usize) -> Vec<TrueLine> {
    let mut lines = Vec::new();
    let mut next = 0;
    while next < layer.len() {
        let line = layer.line_around(next);
        next = line.end;
        let cells: Vec<usize> = line.collect();
        for cell in cells.split(|&index| letter(layer, index) == '\t') {
            let (Some(&first), Some(&last)) = (cell.first(), cell.last()) else {
                continue;
            };
            let range = first..last + 1;
            let quad = turned(layer.tight_areas(range.clone())[0], quarters);
            let (from, to, below) = (quad.top_start, quad.top_end, quad.bottom_start);
            let length = (to.x - from.x).hypot(to.y - from.y);
            let mut line = TrueLine {
                text: layer.text_in(range.clone(), LineBreaks::KeepLines),
                from,
                along: ((to.x - from.x) / length, (to.y - from.y) / length),
                length,
                height: (below.x - from.x).hypot(below.y - from.y),
                middles: Vec::new(),
            };
            line.middles = range
                .map(|index| {
                    let quad = turned(layer.tight_areas(index..index + 1)[0], quarters);
                    line.place(middle_of(&quad)).0
                })
                .collect();
            lines.push(line);
        }
    }
    lines
}

#[derive(Default)]
struct Score {
    characters: usize,
    wrong: usize,
    wrong_letters: usize,
    words: usize,
    words_right: usize,
    extra: usize,
}

impl Score {
    fn add(&mut self, other: &Self) {
        self.characters += other.characters;
        self.wrong += other.wrong;
        self.wrong_letters += other.wrong_letters;
        self.words += other.words;
        self.words_right += other.words_right;
        self.extra += other.extra;
    }

    fn print(&self, name: &str, rest: &str) {
        let share = |part: usize, all: usize| 100.0 * part as f32 / all.max(1) as f32;
        println!(
            "{name:<40} {:>6} {:>6.2}% {:>6.2}% {:>6.1}% {:>6} {rest}",
            self.characters,
            share(self.wrong, self.characters),
            share(self.wrong_letters, self.characters),
            share(self.words_right, self.words),
            self.extra,
        );
    }
}

fn compare(name: &str, truth: &TextLayer, read: &TextLayer, quarters: usize) -> Score {
    let shows_errors = std::env::var("SHOW").is_ok();
    let lines = true_lines(truth, quarters);
    let mut found: Vec<Vec<(f32, char)>> = vec![Vec::new(); lines.len()];
    let mut extra = String::new();
    let (mut above, mut below, mut seen) = (0.0, 0.0, 0.0);
    for index in 0..read.len() {
        let value = letter(read, index);
        let Some(quad) = read.tight_areas(index..index + 1).first().copied() else {
            continue;
        };
        let middle = middle_of(&quad);
        match lines.iter().position(|line| line.holds(middle)) {
            Some(home) => {
                let line = &lines[home];
                above += line.place(quad.top_start).1.abs() / line.height;
                below += (line.place(quad.bottom_end).1 - line.height).abs() / line.height;
                seen += 1.0;
                found[home].push((line.place(middle).0, value));
            }
            None if !value.is_whitespace() => extra.push(value),
            None => {}
        }
    }
    let mut score = Score {
        extra: extra.chars().count(),
        ..Score::default()
    };
    let (mut shift, mut pairs) = (0.0, 0.0);
    for (line, letters) in lines.iter().zip(&mut found) {
        letters.sort_by(|a, b| a.0.total_cmp(&b.0));
        let text: String = letters.iter().map(|(_, value)| value).collect();
        let (wanted, got) = (plain(&line.text), plain(&text));
        let alignment = align(&wanted, &got);
        let dense = |text: &[char]| {
            text.iter()
                .copied()
                .filter(|c| *c != ' ')
                .collect::<Vec<_>>()
        };
        score.characters += wanted.len();
        score.wrong += alignment.errors;
        score.wrong_letters += align(&dense(&wanted), &dense(&got)).errors;
        if wanted.len() == line.middles.len() && got.len() == letters.len() {
            for (i, j) in alignment.equal {
                shift += (line.middles[i] - letters[j].0).abs() / line.height;
                pairs += 1.0;
            }
        }
        let got: String = got.iter().collect();
        let wanted: String = wanted.iter().collect();
        for word in wanted.split(' ') {
            score.words += 1;
            score.words_right += usize::from(got.split(' ').any(|read| read == word));
        }
        if shows_errors && wanted != got {
            println!("   - {wanted}\n   + {got}");
        }
    }
    if shows_errors && !extra.is_empty() {
        println!("   beside all lines: {extra}");
    }
    let whole = |layer: &TextLayer| plain(&layer.text_in(0..layer.len(), LineBreaks::KeepLines));
    let (wanted, got) = (whole(truth), whole(read));
    let order = 100.0 * align(&wanted, &got).errors as f32 / wanted.len().max(1) as f32;
    let rest = format!(
        "{:>6.3} {:>6.3} {:>6.3} {order:>6.2}%",
        shift / f32::max(pairs, 1.0),
        above / f32::max(seen, 1.0),
        below / f32::max(seen, 1.0)
    );
    score.print(name, &rest);
    score
}

fn read_scan(recognizer: &Recognizer, raster: Raster, size: (f32, f32)) -> Arc<TextLayer> {
    let mut scan = Book::default();
    let mut sheet = Sheet::new(size);
    let pixels = (raster.width as u32, raster.height as u32);
    sheet.place_picture(pixels, raster.rgb, [0.0, 0.0, size.0, size.1]);
    scan.add(sheet);
    let document = Document::from_bytes(scan.into_pdf(), None).expect("the scan is valid");
    let drawn = render(&document, 0, DOTS_PER_INCH);
    let picture = Picture::from_rgb(drawn.width as u32, drawn.height as u32, drawn.rgb)
        .expect("the scan has a size");
    let lines = recognizer
        .read(&picture, &Request::whole_page(DOTS_PER_INCH / 72.0))
        .expect("the models work");
    let layers = TextLayers::new(document);
    layers.add_recognized(0, &lines);
    layers.get(0).expect("the page exists")
}

fn main() {
    recto_render::initialize();
    let folder = models_folder().expect("RECTO_MODELS names the folder of the models");
    let models = Models::in_folder(&folder).expect("the models are complete");
    let recognizer = Recognizer::new(models, 4).expect("the models can be loaded");
    let mut book = Book::default()
        .with_font("Sans", Font::bundled("LiberationSans-Regular"))
        .with_font("Serif", Font::bundled("LiberationSerif-Regular"))
        .with_font("Mono", Font::bundled("LiberationMono-Regular"));
    let mut hands = Vec::new();
    for path in std::env::args().skip(1) {
        let path = Path::new(&path);
        let name = path.file_stem().expect("fonts are files").to_string_lossy();
        let name = name.replace('-', "");
        book = book.with_font(&name, Font::open(path));
        hands.push(name);
    }
    let mut cases = Cases {
        book,
        list: Vec::new(),
    };
    cases.add_languages();
    cases.add_poor_scans();
    cases.add_layouts();
    cases.add_colors();
    for font in &hands {
        cases.add_handwriting(font, false);
        cases.add_handwriting(font, true);
    }

    let document = Document::from_bytes(cases.book.into_pdf(), None).expect("the book is valid");
    let truths = TextLayers::new(document.clone());
    let filter = std::env::var("ONLY").unwrap_or_default();
    println!(
        "{:<40} {:>6} {:>7} {:>7} {:>7} {:>6} {:>6} {:>6} {:>6} {:>7}",
        "page", "chars", "wrong", "letters", "words", "extra", "place", "top", "bottom", "order"
    );
    let mut total = Score::default();
    for (page, case) in cases.list.into_iter().enumerate() {
        if !case.name.contains(&filter) {
            continue;
        }
        let drawn = render(&document, page, SCANNED_AT);
        let raster = (case.change)(drawn).turned(case.quarters);
        let size = if case.quarters.is_multiple_of(2) {
            A4
        } else {
            (A4.1, A4.0)
        };
        let read = read_scan(&recognizer, raster, size);
        let truth = truths.get(page).expect("the page exists");
        total.add(&compare(&case.name, &truth, &read, case.quarters));
    }
    total.print("all", "");
}
