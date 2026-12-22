use recto_document::Document;
use recto_document::hayro_syntax::object::dict::Dict;
use recto_document::hayro_syntax::object::{MaybeRef, Object, ObjectIdentifier};
use recto_document::hayro_syntax::xref::XRef;
use sha2::{Digest, Sha256};
use std::collections::HashMap;

const DEEPEST: u32 = 40;
const MOST_OBJECTS: usize = 200_000;
const LEFT_OUT: [&[u8]; 6] = [
    b"Parent",
    b"StructParent",
    b"StructParents",
    b"LastModified",
    b"PieceInfo",
    b"Metadata",
];

pub(crate) type Digested = [u8; 32];

#[derive(Default)]
pub(crate) struct Identities {
    streams: HashMap<ObjectIdentifier, Digested>,
}

struct Walk<'d, 'i> {
    xref: &'d XRef,
    hasher: Sha256,
    seen: HashMap<ObjectIdentifier, usize>,
    objects: usize,
    identities: &'i mut Identities,
}

impl Identities {
    pub(crate) fn of_page(&mut self, document: &Document, page: usize) -> Option<Digested> {
        let pdf_page = document.pdf().pages().get(page)?;
        let geometry = document.geometry(page)?;
        let mut walk = Walk {
            xref: pdf_page.xref(),
            hasher: Sha256::new(),
            seen: HashMap::new(),
            objects: 0,
            identities: self,
        };
        for number in geometry.user_space_to_page().as_coeffs() {
            walk.hasher.update(number.to_le_bytes());
        }
        walk.hasher.update(geometry.size().width.to_le_bytes());
        walk.hasher.update(geometry.size().height.to_le_bytes());
        if let Some(contents) = pdf_page.raw().get_raw::<Object<'_>>(b"Contents") {
            walk.visit(contents, 0)?;
        }
        let resources = pdf_page.resources();
        for part in [
            &resources.ext_g_states,
            &resources.fonts,
            &resources.properties,
            &resources.color_spaces,
            &resources.x_objects,
            &resources.patterns,
            &resources.shadings,
        ] {
            walk.visit_dictionary(part, 0)?;
        }
        Some(walk.hasher.finalize().into())
    }
}

impl Walk<'_, '_> {
    fn tag(&mut self, kind: u8, length: usize) {
        self.hasher.update([kind]);
        self.hasher.update((length as u64).to_le_bytes());
    }

    fn visit(&mut self, object: MaybeRef<Object<'_>>, depth: u32) -> Option<()> {
        self.objects += 1;
        if self.objects > MOST_OBJECTS {
            return None;
        }
        let object = match object {
            MaybeRef::NotRef(object) => object,
            MaybeRef::Ref(reference) => {
                let id = ObjectIdentifier::from(reference);
                let number = self.seen.len();
                if let Some(&known) = self.seen.get(&id) {
                    self.tag(b'k', known);
                    return Some(());
                }
                self.seen.insert(id, number);
                match self.xref.get::<Object<'_>>(id) {
                    Some(object) => object,
                    None => {
                        self.tag(b'0', 0);
                        return Some(());
                    }
                }
            }
        };
        self.visit_value(&object, depth)
    }

    fn visit_value(&mut self, object: &Object<'_>, depth: u32) -> Option<()> {
        if depth > DEEPEST {
            self.tag(b'd', 0);
            return Some(());
        }
        match object {
            Object::Null(_) => self.tag(b'0', 0),
            Object::Boolean(value) => self.tag(b'b', usize::from(*value)),
            Object::Number(value) => {
                self.tag(b'n', 0);
                self.hasher.update(value.as_f64().to_le_bytes());
            }
            Object::String(value) => {
                self.tag(b's', value.as_bytes().len());
                self.hasher.update(value.as_bytes());
            }
            Object::Name(value) => {
                self.tag(b'N', value.as_ref().len());
                self.hasher.update(value.as_ref());
            }
            Object::Array(values) => {
                self.tag(b'[', 0);
                for value in values.raw_iter() {
                    self.visit(value, depth + 1)?;
                }
                self.tag(b']', 0);
            }
            Object::Dict(dictionary) => self.visit_dictionary(dictionary, depth)?,
            Object::Stream(stream) => {
                self.visit_dictionary(stream.dict(), depth)?;
                let digest = self.digest_of(stream.dict().obj_id(), &stream.raw_data());
                self.hasher.update(digest);
            }
        }
        Some(())
    }

    fn digest_of(&mut self, id: Option<ObjectIdentifier>, data: &[u8]) -> Digested {
        if let Some(known) = id.and_then(|id| self.identities.streams.get(&id)) {
            return *known;
        }
        let digest: Digested = Sha256::digest(data).into();
        if let Some(id) = id {
            self.identities.streams.insert(id, digest);
        }
        digest
    }

    fn visit_dictionary(&mut self, dictionary: &Dict<'_>, depth: u32) -> Option<()> {
        self.tag(b'<', 0);
        for (key, value) in dictionary.entries() {
            if LEFT_OUT.contains(&key.as_ref()) {
                continue;
            }
            self.tag(b'K', key.as_ref().len());
            self.hasher.update(key.as_ref());
            self.visit(value, depth + 1)?;
        }
        self.tag(b'>', 0);
        Some(())
    }
}
