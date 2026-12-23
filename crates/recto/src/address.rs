use crate::session::turns_direction;
use std::ops::Range;
use url::Url;

const LONGEST_SHOWN: usize = 240;
const LONGEST_USER: usize = 16;
const LONGEST_HOST: usize = 255;
const LONGEST_OPENED: usize = recto_document::LONGEST_ADDRESS;
const MAIL_FIELDS: [&str; 5] = ["to", "cc", "bcc", "subject", "body"];
const CUT: char = '…';

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Web,
    Mail,
    Blocked,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address {
    pub kind: Kind,
    pub shown: String,
    pub strong: Range<usize>,
    url: Option<String>,
}

fn shortened(text: &str, longest: usize) -> String {
    let mut shown: String = text
        .chars()
        .take(longest)
        .map(|character| {
            if character.is_control() || turns_direction(character) {
                char::REPLACEMENT_CHARACTER
            } else {
                character
            }
        })
        .collect();
    if text.chars().nth(longest).is_some() {
        shown.push(CUT);
    }
    shown
}

impl Address {
    pub fn read(text: &str) -> Self {
        let text = text.trim();
        Self::to_open(text).unwrap_or_else(|| Self {
            kind: Kind::Blocked,
            shown: shortened(text, LONGEST_SHOWN),
            strong: 0..0,
            url: None,
        })
    }

    fn to_open(text: &str) -> Option<Self> {
        if text.len() > LONGEST_OPENED {
            return None;
        }
        let starts_with_www = text
            .get(..4)
            .is_some_and(|start| start.eq_ignore_ascii_case("www."));
        let parsed = match Url::parse(text) {
            Ok(parsed) => parsed,
            Err(_) if starts_with_www => Url::parse(&format!("https://{text}")).ok()?,
            Err(_) => return None,
        };
        match parsed.scheme() {
            "http" | "https" => Self::web(&parsed),
            "mailto" => Self::mail(&parsed),
            _ => None,
        }
    }

    fn web(parsed: &Url) -> Option<Self> {
        let host = parsed.host_str().filter(|host| !host.is_empty())?;
        if host.len() > LONGEST_HOST {
            return None;
        }
        let mut shown = format!("{}://", parsed.scheme());
        let user = match parsed.password() {
            Some(password) => format!("{}:{password}", parsed.username()),
            None => parsed.username().to_owned(),
        };
        if !user.is_empty() {
            shown.push_str(&shortened(&user, LONGEST_USER));
            shown.push('@');
        }
        let start = shown.len();
        shown.push_str(host);
        let strong = start..shown.len();
        if let Some(port) = parsed.port() {
            shown.push_str(&format!(":{port}"));
        }
        let mut rest = parsed.path().to_owned();
        for (sign, part) in [('?', parsed.query()), ('#', parsed.fragment())] {
            if let Some(part) = part {
                rest.push(sign);
                rest.push_str(part);
            }
        }
        shown.push_str(&shortened(&rest, LONGEST_SHOWN));
        Some(Self {
            kind: Kind::Web,
            shown,
            strong,
            url: Some(parsed.as_str().to_owned()),
        })
    }

    fn mail(parsed: &Url) -> Option<Self> {
        let query: Vec<&str> = parsed
            .query()
            .unwrap_or_default()
            .split('&')
            .filter(|field| {
                let name = field.split('=').next().unwrap_or_default();
                MAIL_FIELDS
                    .iter()
                    .any(|known| name.eq_ignore_ascii_case(known))
            })
            .collect();
        let recipients = parsed.path();
        let mut address = recipients.to_owned();
        if !query.is_empty() {
            address.push('?');
            address.push_str(&query.join("&"));
        }
        if address.is_empty() {
            return None;
        }
        let shown = shortened(&address, LONGEST_SHOWN);
        Some(Self {
            kind: Kind::Mail,
            strong: 0..recipients.len().min(shown.len()),
            shown,
            url: Some(format!("mailto:{address}")),
        })
        .filter(|address| address.shown.is_char_boundary(address.strong.end))
    }

    pub fn url(&self) -> Option<&str> {
        self.url.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host_of(text: &str) -> String {
        let address = Address::read(text);
        assert_eq!(address.kind, Kind::Web, "{text}");
        address.shown[address.strong].to_owned()
    }

    #[test]
    fn finds_the_real_host() {
        assert_eq!(host_of("https://example.com/a?b=c"), "example.com");
        assert_eq!(
            host_of("https://bank.com@evil.example/login"),
            "evil.example"
        );
        assert_eq!(
            host_of("https://bank.com:pw@bank.com.evil.example:8080/"),
            "bank.com.evil.example"
        );
        assert_eq!(host_of("www.ghostscript.com"), "www.ghostscript.com");
        assert_eq!(
            Address::read("https://example.com/a?b=c#d").shown,
            "https://example.com/a?b=c#d"
        );
    }

    #[test]
    fn nothing_can_push_the_host_out_of_sight() {
        let user = "www.bank.example%20".repeat(40);
        let address = Address::read(&format!("https://{user}@evil.example/{}", "x".repeat(900)));
        assert!(address.strong.start < 40, "{}", address.shown);
        assert_eq!(&address.shown[address.strong.clone()], "evil.example");
        assert!(address.shown.len() < 400);
        let endless = format!("https://{}evil.example/", "bank.example.".repeat(60));
        assert_eq!(Address::read(&endless).url(), None);
        let huge = format!("https://example.com/{}", "x".repeat(9000));
        assert_eq!(Address::read(&huge).url(), None);
    }

    #[test]
    fn shows_lookalike_letters_as_what_they_are() {
        assert_eq!(host_of("https://аpple.com"), "xn--pple-43d.com");
    }

    #[test]
    fn opens_nothing_but_web_and_mail() {
        for text in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "smb://server/share",
            "../other.pdf",
            "mailto:",
            "",
        ] {
            assert_eq!(Address::read(text).url(), None, "{text}");
        }
    }

    #[test]
    fn mail_shows_every_recipient_and_attaches_nothing() {
        let text = "mailto:a@b.example?bcc=x@evil.example&attach=/etc/passwd&subject=Hi";
        let address = Address::read(text);
        assert_eq!(address.shown, "a@b.example?bcc=x@evil.example&subject=Hi");
        assert_eq!(&address.shown[address.strong.clone()], "a@b.example");
        assert_eq!(
            address.url(),
            Some("mailto:a@b.example?bcc=x@evil.example&subject=Hi")
        );
        let hidden = Address::read("mailto:?to=x@evil.example");
        assert_eq!(hidden.shown, "?to=x@evil.example");
    }
}
