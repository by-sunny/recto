use hayro_interpret::hayro_syntax::object::dict::keys::{FIRST_CHAR, FONT, RESOURCES};
use hayro_interpret::hayro_syntax::object::{Array, Dict, ObjectIdentifier, Stream};
use hayro_interpret::hayro_syntax::page::Resources;
use std::collections::HashSet;

const LARGEST_FIRST_CHARACTER: f64 = 65_535.0;
const DEEPEST_NESTING: u32 = 50;

#[derive(Default)]
pub(crate) struct FontGuard {
    checked: HashSet<ObjectIdentifier>,
}

impl FontGuard {
    pub(crate) fn accepts(&mut self, resources: &Resources<'_>) -> bool {
        self.accepts_nested(resources, 0)
    }

    fn accepts_nested(&mut self, resources: &Resources<'_>, depth: u32) -> bool {
        if depth > DEEPEST_NESTING {
            return true;
        }
        let fonts = resources
            .fonts
            .keys()
            .filter_map(|name| resources.fonts.get::<Dict<'_>>(name));
        let fonts_in_states = resources.ext_g_states.keys().filter_map(|name| {
            let state = resources.ext_g_states.get::<Dict<'_>>(name)?;
            state.get::<Array<'_>>(FONT)?.iter::<Dict<'_>>().next()
        });
        for font in fonts.chain(fonts_in_states) {
            if !self.accepts_font(&font, depth) {
                return false;
            }
        }
        for name in resources.x_objects.keys() {
            let Some(form) = resources.x_objects.get::<Stream<'_>>(name) else {
                continue;
            };
            if !self.accepts_dictionary(form.dict(), depth) {
                return false;
            }
        }
        true
    }

    fn accepts_font(&mut self, font: &Dict<'_>, depth: u32) -> bool {
        let first = font.get::<f64>(FIRST_CHAR).unwrap_or_default();
        first <= LARGEST_FIRST_CHARACTER && self.accepts_dictionary(font, depth)
    }

    fn accepts_dictionary(&mut self, dictionary: &Dict<'_>, depth: u32) -> bool {
        if let Some(id) = dictionary.obj_id()
            && !self.checked.insert(id)
        {
            return true;
        }
        let accepted = dictionary
            .get::<Dict<'_>>(RESOURCES)
            .is_none_or(|resources| self.accepts_nested(&Resources::new(resources), depth + 1));
        if !accepted && let Some(id) = dictionary.obj_id() {
            self.checked.remove(&id);
        }
        accepted
    }
}
