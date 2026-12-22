use super::writer::put_name;
use super::{DEPTH_LIMIT, put_plain_object};
use recto_document::Document;
use recto_document::hayro_syntax::content::UntypedIter;
use recto_document::hayro_syntax::object::{Array, Dict, MaybeRef, Name, Object, ObjectIdentifier};
use std::collections::HashSet;

const INVISIBLE_TEXT: f64 = 3.0;
const CLIPPING_TEXT: f64 = 7.0;
const FIRST_CLIPPING_MODE: f64 = 4.0;

#[derive(Debug, Default)]
pub(super) struct Layers {
    off: HashSet<ObjectIdentifier>,
}

pub(super) type HiddenNames = HashSet<Vec<u8>>;

impl Layers {
    pub fn of(document: &Document) -> Option<Self> {
        let xref = document.pdf().xref();
        let properties = xref
            .get::<Dict<'_>>(xref.root_id())?
            .get::<Dict<'_>>("OCProperties")?;
        let mut layers = Self::default();
        let Some(shown_first) = properties.get::<Dict<'_>>("D") else {
            return Some(layers);
        };
        if shown_first.get::<Name<'_>>("BaseState").as_deref() == Some(b"OFF") {
            layers.off = references(&properties, "OCGs");
        }
        for id in references(&shown_first, "ON") {
            layers.off.remove(&id);
        }
        layers.off.extend(references(&shown_first, "OFF"));
        Some(layers)
    }

    pub fn hides(&self, object: &Dict<'_>) -> bool {
        self.hides_entry(object, b"OC")
    }

    pub fn hidden_names(&self, resources: Option<&Dict<'_>>) -> HiddenNames {
        let Some(properties) = resources.and_then(|owner| owner.get::<Dict<'_>>("Properties"))
        else {
            return HiddenNames::new();
        };
        properties
            .keys()
            .filter(|name| self.hides_entry(&properties, name.as_ref()))
            .map(|name| name.as_ref().to_vec())
            .collect()
    }

    fn hides_entry(&self, owner: &Dict<'_>, key: &[u8]) -> bool {
        let Some(layer) = owner.get::<Dict<'_>>(key) else {
            return false;
        };
        if layer.get::<Name<'_>>("Type").as_deref() == Some(b"OCMD") {
            self.hides_membership(&layer)
        } else {
            owner
                .get_ref(key)
                .is_some_and(|reference| self.off.contains(&reference.into()))
        }
    }

    fn hides_membership(&self, membership: &Dict<'_>) -> bool {
        let members = references(membership, "OCGs");
        if members.is_empty() {
            return false;
        }
        let mut off = members.iter().map(|id| self.off.contains(id));
        let shown = match membership.get::<Name<'_>>("P").as_deref() {
            Some(b"AllOn") => off.all(|off| !off),
            Some(b"AnyOff") => off.any(|off| off),
            Some(b"AllOff") => off.all(|off| off),
            _ => off.any(|off| !off),
        };
        !shown
    }
}

fn references(owner: &Dict<'_>, key: &str) -> HashSet<ObjectIdentifier> {
    match owner.get_raw::<Object<'_>>(key) {
        Some(MaybeRef::NotRef(Object::Array(items))) => references_in(&items),
        Some(MaybeRef::Ref(reference)) => match owner.get::<Object<'_>>(key) {
            Some(Object::Array(items)) => references_in(&items),
            _ => HashSet::from([reference.into()]),
        },
        _ => HashSet::new(),
    }
}

fn references_in(items: &Array<'_>) -> HashSet<ObjectIdentifier> {
    items
        .raw_iter()
        .filter_map(|item| item.as_obj_ref())
        .map(ObjectIdentifier::from)
        .collect()
}

pub(super) fn visible_part(content: &[u8], hidden: &HiddenNames) -> Vec<u8> {
    let mut output = Vec::with_capacity(content.len());
    let mut sections: Vec<bool> = Vec::new();
    let mut text_mode = 0.0;
    let mut saved_modes = Vec::new();
    let mut instructions = UntypedIter::new(content);
    while let Some(instruction) = instructions.next() {
        let operator: &[u8] = instruction.operator;
        let operands: Vec<_> = instruction.operands().collect();
        let is_visible = sections.last().copied().unwrap_or(true);
        match operator {
            b"BDC" | b"BMC" => {
                let names_hidden_layer = match &operands[..] {
                    [Object::Name(tag), Object::Name(layer)] => {
                        tag.as_ref() == b"OC" && hidden.contains(layer.as_ref())
                    }
                    _ => false,
                };
                sections.push(is_visible && !names_hidden_layer);
                put_operation(&mut output, &operands, operator);
                continue;
            }
            b"EMC" => {
                sections.pop();
            }
            b"q" => saved_modes.push(text_mode),
            b"Q" => text_mode = saved_modes.pop().unwrap_or(text_mode),
            b"Tr" => {
                if let [Object::Number(mode)] = &operands[..] {
                    text_mode = mode.as_f64();
                }
            }
            _ => {}
        }
        if is_visible {
            put_operation(&mut output, &operands, operator);
            continue;
        }
        match operator {
            b"S" | b"s" | b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*" => {
                output.extend_from_slice(b"n\n");
            }
            b"sh" | b"Do" | b"BI" => {}
            b"Tj" | b"TJ" | b"'" | b"\"" => {
                let unpainted = if text_mode >= FIRST_CLIPPING_MODE {
                    CLIPPING_TEXT
                } else {
                    INVISIBLE_TEXT
                };
                output.extend_from_slice(format!("{unpainted} Tr\n").as_bytes());
                put_operation(&mut output, &operands, operator);
                output.extend_from_slice(format!("{text_mode} Tr\n").as_bytes());
            }
            _ => put_operation(&mut output, &operands, operator),
        }
    }
    output
}

fn put_operation(output: &mut Vec<u8>, operands: &[&Object<'_>], operator: &[u8]) {
    if operator == b"BI" {
        if let Some(Object::Stream(image)) = operands.last() {
            output.extend_from_slice(b"BI");
            for (key, value) in image.dict().entries() {
                output.push(b' ');
                put_name(output, key.as_ref());
                output.push(b' ');
                match value {
                    MaybeRef::NotRef(value) => put_plain_object(output, &value, DEPTH_LIMIT),
                    MaybeRef::Ref(_) => output.extend_from_slice(b"null"),
                }
            }
            output.extend_from_slice(b" ID ");
            output.extend_from_slice(&image.raw_data());
            output.extend_from_slice(b"\nEI\n");
        }
        return;
    }
    for operand in operands {
        put_plain_object(output, operand, DEPTH_LIMIT);
        output.push(b' ');
    }
    output.extend_from_slice(operator);
    output.push(b'\n');
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(content: &str) -> String {
        let hidden = HiddenNames::from([b"Off".to_vec()]);
        let part = visible_part(content.as_bytes(), &hidden);
        String::from_utf8(part)
            .unwrap()
            .replace('\n', " ")
            .trim()
            .to_owned()
    }

    #[test]
    fn hidden_shapes_disappear_but_their_state_stays() {
        assert_eq!(
            shown("/OC /Off BDC 1 0 0 rg 0 0 5 5 re W f /X Do /S sh EMC 9 9 m f"),
            "/OC /Off BDC 1 0 0 rg 0 0 5 5 re W n EMC 9 9 m f"
        );
        assert_eq!(
            shown("/OC /On BDC 0 0 5 5 re f EMC"),
            "/OC /On BDC 0 0 5 5 re f EMC"
        );
    }

    #[test]
    fn hidden_text_still_moves_what_follows() {
        assert_eq!(
            shown("BT 1 Tr /OC /Off BDC (a\\)) Tj EMC (b) Tj ET"),
            "BT 1 Tr /OC /Off BDC 3 Tr <6129> Tj 1 Tr EMC <62> Tj ET"
        );
        assert_eq!(
            shown("q 5 Tr Q /OC /Off BDC [(a) -20] TJ EMC"),
            "q 5 Tr Q /OC /Off BDC 3 Tr [ <61> -20] TJ 0 Tr EMC"
        );
    }

    #[test]
    fn nested_sections_stay_hidden_until_the_outer_one_ends() {
        assert_eq!(
            shown("/OC /Off BDC /P << /MCID 0 >> BDC f EMC f EMC f"),
            "/OC /Off BDC /P << /MCID 0 >> BDC n EMC n EMC f"
        );
    }

    #[test]
    fn pictures_within_the_content_survive() {
        let content = "BI /W 2 /H 1 /BPC 8 /CS /G ID ab EI f";
        assert_eq!(shown(content), "BI /BPC 8 /CS /G /H 1 /W 2 ID ab  EI f");
        assert_eq!(
            shown(&format!("/OC /Off BDC {content} EMC")),
            "/OC /Off BDC n EMC"
        );
    }
}
