pub(crate) const BLANK: usize = 0;

#[derive(Debug)]
pub(crate) struct Alphabet {
    characters: Vec<Option<char>>,
}

impl Alphabet {
    pub(crate) fn from_lines(text: &str) -> Self {
        let listed = text.split('\n').map(|line| {
            let mut characters = line.trim_end_matches('\r').chars();
            characters.next().filter(|_| characters.next().is_none())
        });
        Self {
            characters: [None]
                .into_iter()
                .chain(listed.map(|character| character.map(plain_form)))
                .chain([Some(' ')])
                .collect(),
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.characters.len()
    }

    pub(crate) fn character(&self, class: usize) -> Option<char> {
        self.characters.get(class).copied().flatten()
    }
}

fn plain_form(character: char) -> char {
    match character {
        '\u{2236}' => ':',
        '\u{2217}' => '*',
        '\u{2223}' => '|',
        '\u{223C}' => '~',
        _ => character,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classes_are_numbered_after_the_blank_and_before_the_space() {
        let alphabet = Alphabet::from_lines("a\nß\n∶\nxy");
        assert_eq!(alphabet.len(), 6);
        let characters: Vec<Option<char>> = (0..7).map(|class| alphabet.character(class)).collect();
        assert_eq!(
            characters,
            [None, Some('a'), Some('ß'), Some(':'), None, Some(' '), None]
        );
    }
}
