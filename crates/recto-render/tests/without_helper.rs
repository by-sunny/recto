#[path = "../src/sample.rs"]
#[allow(dead_code)]
mod sample;
#[path = "support/stage.rs"]
#[allow(dead_code)]
mod stage;

use recto_render::{PageState, Settings};
use sample::mixed_page;
use stage::Stage;
use std::time::Duration;

#[test]
fn pages_are_drawn_even_when_initialize_was_not_called() {
    let stage = Stage::open(mixed_page(), Settings::default());
    for scale in [1.0, 2.5] {
        let area = stage.show(&[0], scale)[0];
        let shown = stage.wait_for_page(area, Duration::from_secs(30));
        assert_eq!(shown.state, PageState::Complete);
    }
    let mut bands = stage.renderer.print(0, 150.0).into_iter().flatten();
    assert!(bands.all(|band| band.is_ok()));
}
