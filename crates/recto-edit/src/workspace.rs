use crate::drawing::Assets;
use crate::error::SaveError;
use crate::file::{Body, Dictionary, NewObjects, Value};
use recto_document::Document;
use recto_document::hayro_syntax::object::{Object, ObjectIdentifier};
use std::collections::BTreeMap;

const DISPLAY_SIZE_LIMIT: usize = 32 << 20;

pub(crate) struct Workspace<'a> {
    document: &'a Document,
    pub assets: Assets,
    edited: BTreeMap<ObjectIdentifier, Dictionary>,
}

impl<'a> Workspace<'a> {
    pub fn new(document: &'a Document, next_object_number: u32) -> Self {
        Self {
            document,
            assets: Assets::starting_at(next_object_number),
            edited: BTreeMap::new(),
        }
    }

    pub fn has_room_for_display(&self) -> bool {
        self.assets.objects.stream_size() < DISPLAY_SIZE_LIMIT
    }

    pub fn edit(&mut self, id: ObjectIdentifier) -> Result<&mut Dictionary, SaveError> {
        if !self.edited.contains_key(&id) {
            let Some(Object::Dict(source)) = self.document.pdf().xref().get::<Object<'_>>(id)
            else {
                return Err(SaveError::Damaged);
            };
            self.edited.insert(id, Dictionary::copy_of(&source)?);
        }
        self.edited.get_mut(&id).ok_or(SaveError::Damaged)
    }

    pub fn replace(&mut self, id: ObjectIdentifier, dictionary: Dictionary) {
        self.edited.insert(id, dictionary);
    }

    pub fn finish(self) -> Result<NewObjects, SaveError> {
        let Assets { mut objects, fonts } = self.assets;
        for (id, dictionary) in self.edited {
            objects.set(id, Body::Value(Value::Dictionary(dictionary)));
        }
        fonts
            .embed(&mut objects)
            .map_err(|_| SaveError::Unverified)?;
        Ok(objects)
    }
}
