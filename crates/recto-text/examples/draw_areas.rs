use hayro::hayro_interpret::InterpreterSettings;
use hayro::kurbo::{Affine, BezPath, Point};
use hayro::vello_cpu::color::{AlphaColor, Srgb};
use hayro::vello_cpu::{Pixmap, RasterizerSettings, RenderContext, Resources, TargetInit};
use hayro::{RenderCache, RenderSettings, render_into};
use recto_document::{Document, PagePoint};
use recto_text::{
    SearchOptions, SearchPattern, Selection, SelectionUnit, TextLayer, TextLayers, TextQuad,
};
use std::path::Path;

const USAGE: &str = "usage: draw_areas FILE PAGE SCALE OUTPUT.png (lines | words | characters | \
                     find TEXT | (character | word | line | paragraph) X1 Y1 X2 Y2)";

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [path, page, scale, output, mode, rest @ ..] = arguments.as_slice() else {
        panic!("{USAGE}");
    };
    let page = page.parse::<usize>().expect(USAGE) - 1;
    let scale: f64 = scale.parse().expect(USAGE);
    let document = Document::open(Path::new(path), None).expect("the file should open");
    let layers = TextLayers::new(document.clone());
    let layer = layers.get(page).expect("the page should exist");
    let groups = match mode.as_str() {
        "lines" => every(&layer, TextLayer::line_around),
        "words" => every(&layer, TextLayer::word_around),
        "characters" => every(&layer, |_, character| character..character + 1),
        "find" => {
            let pattern = SearchPattern::new(&rest[0], SearchOptions::default());
            let matches = layer.find(&pattern);
            matches
                .into_iter()
                .map(|range| layer.areas(range))
                .collect()
        }
        _ => {
            let unit = match mode.as_str() {
                "character" => SelectionUnit::Character,
                "word" => SelectionUnit::Word,
                "line" => SelectionUnit::Line,
                "paragraph" => SelectionUnit::Paragraph,
                _ => panic!("{USAGE}"),
            };
            let numbers: Vec<f32> = rest.iter().map(|n| n.parse().expect(USAGE)).collect();
            let point = |index: usize| PagePoint {
                x: numbers[index],
                y: numbers[index + 1],
            };
            let mut selection = Selection::begin(&layer, page, point(0), unit);
            selection.extend_to(&layer, page, point(2));
            println!("{}", selection.text(&layers, Default::default()));
            vec![selection.areas_on(page, &layer)]
        }
    };
    let image = draw(&document, page, scale, &groups);
    std::fs::write(output, image).expect("the picture should be written");
}

fn every(
    layer: &TextLayer,
    unit: impl Fn(&TextLayer, usize) -> std::ops::Range<usize>,
) -> Vec<Vec<TextQuad>> {
    let mut groups = Vec::new();
    let mut next = 0;
    while next < layer.len() {
        let range = unit(layer, next);
        next = range.end.max(next + 1);
        groups.push(layer.areas(range));
    }
    groups
}

fn draw(document: &Document, page: usize, scale: f64, groups: &[Vec<TextQuad>]) -> Vec<u8> {
    let geometry = document.geometry(page).expect("the page should exist");
    let size = geometry.size();
    let mut context = RenderContext::new(
        (f64::from(size.width) * scale) as u16,
        (f64::from(size.height) * scale) as u16,
    );
    render_into(
        &document.pdf().pages()[page],
        &RenderCache::new(),
        &InterpreterSettings::default(),
        &RenderSettings::default(),
        &mut context,
        Affine::scale(scale) * geometry.user_space_to_page(),
    );
    let colors: [AlphaColor<Srgb>; 2] = [
        AlphaColor::from_rgba8(40, 120, 255, 90),
        AlphaColor::from_rgba8(255, 140, 0, 90),
    ];
    context.set_transform(Affine::scale(scale));
    for (index, group) in groups.iter().enumerate() {
        context.set_paint(colors[index % 2]);
        for quad in group {
            let mut path = BezPath::new();
            for (corner, point) in quad.corners().iter().enumerate() {
                let point = Point::new(point.x.into(), point.y.into());
                if corner == 0 {
                    path.move_to(point);
                } else {
                    path.line_to(point);
                }
            }
            path.close_path();
            context.fill_path(&path);
        }
    }
    context.flush();
    let mut pixmap = Pixmap::new(context.width(), context.height());
    context.render_with(
        &mut pixmap,
        &mut Resources::default(),
        RasterizerSettings {
            target_init: TargetInit::Clear(AlphaColor::from_rgba8(255, 255, 255, 255)),
            ..Default::default()
        },
    );
    pixmap.into_png().expect("the picture should be encoded")
}
