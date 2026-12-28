use recto_document::hayro_syntax::object::{Dict, Object, Stream};
use recto_document::{decode_text_string, unpack_within};
use std::collections::HashSet;

const LARGEST_TEMPLATE: usize = 16 << 20;
const MOST_PACKETS: usize = 64;

#[derive(Default)]
pub(super) struct CalculatedNames(HashSet<String>);

impl CalculatedNames {
    pub fn read(form: &Dict<'_>) -> Self {
        let template = template_of(form);
        let names = template
            .as_ref()
            .and_then(|template| unpack_within(template, LARGEST_TEMPLATE))
            .map(|template| names_of_calculated_fields(&template));
        Self(names.unwrap_or_default())
    }

    pub fn covers(&self, full_name: &str) -> bool {
        !self.0.is_empty() && self.0.contains(own_name(full_name))
    }
}

fn own_name(full_name: &str) -> &str {
    let last = full_name.rsplit('.').next().unwrap_or(full_name);
    last.split_once('[').map_or(last, |(name, _)| name)
}

fn template_of<'a>(form: &Dict<'a>) -> Option<Stream<'a>> {
    match form.get::<Object<'a>>("XFA")? {
        Object::Stream(every_packet) => Some(every_packet),
        Object::Array(packets) => {
            let mut packets = packets.iter::<Object<'a>>().take(MOST_PACKETS);
            packets.find(|packet| {
                matches!(packet, Object::String(name)
                    if decode_text_string(name.as_bytes()) == "template")
            })?;
            packets.next()?.into_stream()
        }
        _ => None,
    }
}

fn names_of_calculated_fields(template: &[u8]) -> HashSet<String> {
    let mut names = HashSet::new();
    let (mut group, mut field) = (None, None);
    let mut calculates = false;
    let mut tags = Tags(template);
    while let Some(tag) = tags.next() {
        match tag.name {
            b"exclGroup" if !tag.is_empty => group = tag.attribute(b"name"),
            b"/exclGroup" => group = None,
            b"field" if !tag.is_empty => field = tag.attribute(b"name"),
            b"/field" => field = None,
            b"calculate" => calculates = !tag.is_empty,
            b"/calculate" => calculates = false,
            b"script" if !tag.is_empty => {
                let Some(script) = tags.take_until(b"</script") else {
                    break;
                };
                if calculates
                    && gives_a_value(script, tag.attribute(b"contentType"))
                    && let Some(name) = field.or(group)
                {
                    names.insert(String::from_utf8_lossy(name).into_owned());
                }
            }
            _ => {}
        }
    }
    names
}

fn gives_a_value(script: &[u8], language: Option<&[u8]>) -> bool {
    let is_blank = script.iter().all(u8::is_ascii_whitespace);
    let is_javascript =
        language.is_some_and(|language| position(language, b"javascript").is_some());
    let only_checks =
        is_javascript && position(script, b"messageBox").is_some() && !sets_a_value(script);
    !is_blank && !only_checks
}

fn sets_a_value(mut script: &[u8]) -> bool {
    const VALUE: &[u8] = b"rawValue";
    while let Some(at) = position(script, VALUE) {
        script = &script[at + VALUE.len()..];
        let after = script.trim_ascii_start();
        let after = match after {
            [b'+' | b'-' | b'*' | b'/', rest @ ..] => rest,
            _ => after,
        };
        if after.starts_with(b"=") && !after.starts_with(b"==") {
            return true;
        }
    }
    false
}

fn position(bytes: &[u8], wanted: &[u8]) -> Option<usize> {
    bytes
        .windows(wanted.len())
        .position(|window| window == wanted)
}

struct Tag<'a> {
    name: &'a [u8],
    attributes: &'a [u8],
    is_empty: bool,
}

impl<'a> Tag<'a> {
    fn new(inside: &'a [u8]) -> Self {
        let whole = inside.strip_suffix(b"/");
        let is_empty = whole.is_some();
        let inside = whole.unwrap_or(inside);
        let end = inside.iter().position(u8::is_ascii_whitespace);
        let (name, attributes) = inside.split_at(end.unwrap_or(inside.len()));
        Self {
            name,
            attributes,
            is_empty,
        }
    }

    fn attribute(&self, wanted: &[u8]) -> Option<&'a [u8]> {
        let mut rest = self.attributes.trim_ascii_start();
        loop {
            let sign = rest.iter().position(|byte| *byte == b'=')?;
            let name = rest[..sign].trim_ascii();
            let (quote, value) = rest[sign + 1..].trim_ascii_start().split_first()?;
            let end = value.iter().position(|byte| byte == quote)?;
            if name == wanted {
                return Some(&value[..end]);
            }
            rest = &value[end + 1..];
        }
    }
}

struct Tags<'a>(&'a [u8]);

impl<'a> Tags<'a> {
    fn take_until(&mut self, end: &[u8]) -> Option<&'a [u8]> {
        let at = position(self.0, end)?;
        let (before, after) = self.0.split_at(at);
        self.0 = &after[end.len()..];
        Some(before)
    }

    fn take_tag(&mut self) -> Option<&'a [u8]> {
        let mut quote = None;
        let end = self.0.iter().position(|byte| match (quote, byte) {
            (Some(open), _) => {
                if *byte == open {
                    quote = None;
                }
                false
            }
            (None, b'"' | b'\'') => {
                quote = Some(*byte);
                false
            }
            (None, _) => *byte == b'>',
        })?;
        let (inside, after) = self.0.split_at(end);
        self.0 = &after[1..];
        Some(inside)
    }
}

impl<'a> Iterator for Tags<'a> {
    type Item = Tag<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        const NO_TAGS: [(&[u8], &[u8]); 3] =
            [(b"![CDATA[", b"]]>"), (b"!--", b"-->"), (b"?", b"?>")];
        loop {
            self.take_until(b"<")?;
            let other = NO_TAGS
                .into_iter()
                .find(|(start, _)| self.0.starts_with(start));
            match other {
                Some((_, end)) => self.take_until(end)?,
                None => return self.take_tag().map(Tag::new),
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn calculated(template: &str) -> Vec<String> {
        let mut names: Vec<_> = names_of_calculated_fields(template.as_bytes())
            .into_iter()
            .collect();
        names.sort_unstable();
        names
    }

    #[test]
    fn a_field_with_a_calculation_is_found() {
        let template = "<?xml version='1.0'?><template xmlns=\"x\"\n><subform name=\"form1\"\n>\
            <field w=\"20mm\" name=\"Total\"\n><ui/><calculate override=\"warning\"\n>\
            <script\n>Sum(First, Second)</script\n></calculate\n></field\n>\
            <field name='Rate'><calculate><script contentType='application/x-javascript'>\
            <![CDATA[if (A.rawValue <B.rawValue) \"it's\";]]></script></calculate></field>\
            <exclGroup name=\"Kind\"><field name=\"One\"/><field name=\"Two\"></field>\
            <calculate><script>1</script></calculate></exclGroup></subform></template>";
        assert_eq!(calculated(template), ["Kind", "Rate", "Total"]);
    }

    #[test]
    fn whatever_gives_no_value_is_no_calculation() {
        let field = |inside: &str| format!("<field name=\"Page\">{inside}</field>");
        for inside in [
            "",
            "<calculate override=\"error\"\n/>",
            "<calculate></calculate><script>1</script>",
            "<calculate><script/></calculate>",
            "<calculate><script> \n </script></calculate>",
            "<event activity=\"ready\"><script>this.rawValue = 1;</script></event>",
            "<!-- <calculate><script>1</script></calculate> -->",
            "<calculate><message><text>1</text></message></calculate>",
            "<calculate><script contentType=\"application/x-javascript\">\
             if (Page.rawValue == null) { xfa.host.messageBox(\"Missing\"); }</script></calculate>",
        ] {
            assert!(calculated(&field(inside)).is_empty(), "{inside}");
        }
        let checked = "<calculate><script contentType=\"application/x-javascript\">\
            this.rawValue += 1; xfa.host.messageBox(\"Done\");</script></calculate>";
        assert_eq!(calculated(&field(checked)), ["Page"]);
    }

    #[test]
    fn broken_templates_end_the_search() {
        for template in [
            "<",
            "<field",
            "<field name=",
            "<field name=\"A",
            "<field name=\"A\"><calculate><script>1",
            "<field name><calculate><script>1</script></calculate>",
            "<field =\"A\"><calculate><script>1</script></calculate>",
            "<calculate><script>1</script></calculate>",
            "<![CDATA[<field name=\"A\"><calculate><script>1</script></calculate>",
        ] {
            assert!(calculated(template).is_empty(), "{template}");
        }
        let whole = "<field name='A' w=\"1\"><calculate><script>1</script></calculate></field>";
        let found = (0..=whole.len()).find(|end| !calculated(&whole[..*end]).is_empty());
        let script_ends = whole.find("></calculate").expect("the end");
        assert_eq!(found, Some(script_ends));
    }

    #[test]
    fn names_of_fields_lose_their_place_and_number() {
        assert_eq!(own_name("form1[0].#subform[2].Total[0]"), "Total");
        assert_eq!(own_name("Total"), "Total");
        assert_eq!(own_name(""), "");
    }
}
