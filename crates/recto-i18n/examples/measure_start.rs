use recto_i18n::{Language, Texts};
use std::hint::black_box;
use std::time::{Duration, Instant, SystemTime};

const ROUNDS: usize = 10_000;

const FIRST_WINDOW: [fn(Texts) -> &'static str; 24] = [
    Texts::annotate_draw,
    Texts::annotate_highlight,
    Texts::annotate_note,
    Texts::annotate_signature,
    Texts::annotate_start,
    Texts::annotate_text,
    Texts::annotate_underline,
    Texts::common_more,
    Texts::edit_undo,
    Texts::file_close_tab,
    Texts::file_tabs,
    Texts::page_next,
    Texts::page_previous,
    Texts::search_field,
    Texts::search_open,
    Texts::sidebar_annotations,
    Texts::sidebar_contents,
    Texts::sidebar_pages,
    Texts::sidebar_show,
    Texts::view_actual_size,
    Texts::view_dark_pages,
    Texts::view_fit_width,
    Texts::view_zoom_in,
    Texts::view_zoom_out,
];

fn first_window(texts: Texts) {
    for label in FIRST_WINDOW {
        black_box(label(texts));
    }
    black_box(texts.percent(black_box(1.2)));
    black_box(texts.page_position(black_box(1), black_box(477)));
}

fn median(mut durations: Vec<Duration>) -> Duration {
    durations.sort_unstable();
    durations[durations.len() / 2]
}

fn main() {
    let started = Instant::now();
    let texts = Texts::for_system();
    let chosen = started.elapsed();
    first_window(texts);
    let first = started.elapsed();
    println!("language {}", texts.language().tag());
    println!("first run: language {chosen:?}, with all texts of the first window {first:?}");
    let started = Instant::now();
    let today = texts.date_time(SystemTime::now()).unwrap_or_default();
    println!("first date: {today} after {:?}", started.elapsed());
    for language in Language::ALL {
        let durations = (0..ROUNDS)
            .map(|_| {
                let started = Instant::now();
                black_box(Language::from_system());
                first_window(black_box(Texts::new(language)));
                started.elapsed()
            })
            .collect();
        println!("{:>5}: median {:?}", language.tag(), median(durations));
    }
}
