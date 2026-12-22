use crate::job::Edition;
use recto_document::{Document, PageSize};
use std::collections::HashMap;

#[derive(Clone)]
pub(crate) struct Library {
    newest: Edition,
    current: (Edition, Document),
    changed: HashMap<usize, Edition>,
    substitutes: HashMap<usize, (Edition, Document)>,
}

impl Library {
    pub fn new(document: Document) -> Self {
        Self {
            newest: Edition::default(),
            current: (Edition::default(), document),
            changed: HashMap::new(),
            substitutes: HashMap::new(),
        }
    }

    pub fn current(&self) -> &(Edition, Document) {
        &self.current
    }

    pub fn document(&self) -> &Document {
        &self.current.1
    }

    pub fn page_size(&self, page: usize) -> Option<PageSize> {
        self.document().page_size(page)
    }

    pub fn edition_of(&self, page: usize) -> Edition {
        match self.substitutes.get(&page) {
            Some((edition, _)) => *edition,
            None => self.changed.get(&page).copied().unwrap_or_default(),
        }
    }

    pub fn source_of(&self, page: usize) -> &(Edition, Document) {
        self.substitutes.get(&page).unwrap_or(&self.current)
    }

    pub fn uses(&self, edition: Edition) -> bool {
        self.current.0 == edition
            || self
                .substitutes
                .values()
                .any(|(known, _)| *known == edition)
    }

    pub fn replace(&mut self, document: Document, named_pages: &[usize]) -> Vec<usize> {
        let former = self.document();
        let mut changed: Vec<usize> = (0..document.page_count())
            .filter(|page| document.page_size(*page) != former.page_size(*page))
            .collect();
        changed.extend(named_pages);
        let edition = self.next_edition();
        for page in &changed {
            self.changed.insert(*page, edition);
            self.substitutes.remove(page);
        }
        self.current = (edition, document);
        changed
    }

    pub fn substitute(&mut self, page: usize, document: Option<Document>) {
        match document {
            Some(document) => {
                let edition = self.next_edition();
                self.substitutes.insert(page, (edition, document));
            }
            None => {
                self.substitutes.remove(&page);
            }
        }
    }

    fn next_edition(&mut self) -> Edition {
        self.newest = Edition(self.newest.0 + 1);
        self.newest
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample::Sample;

    fn pages(sizes: &[u32]) -> Document {
        let mut sample = Sample::new();
        for size in sizes {
            sample.add_page(*size, 100, "", "");
        }
        sample.document()
    }

    #[test]
    fn only_named_and_resized_pages_change() {
        let mut library = Library::new(pages(&[100, 100, 100]));
        library.replace(pages(&[100, 100, 200, 100]), &[0]);
        let editions: Vec<_> = (0..4).map(|page| library.edition_of(page).0).collect();
        assert_eq!(editions, vec![1, 0, 1, 1]);
        assert_eq!(library.source_of(1).0, Edition(1));
    }

    #[test]
    fn a_substitute_covers_one_page_until_it_is_taken_back_or_replaced() {
        let mut library = Library::new(pages(&[100, 100]));
        library.substitute(1, Some(pages(&[100, 100])));
        assert_eq!(library.edition_of(1), Edition(1));
        assert_eq!(library.edition_of(0), Edition(0));
        assert!(library.uses(Edition(0)) && library.uses(Edition(1)));
        library.substitute(1, None);
        assert_eq!(library.edition_of(1), Edition(0));
        assert!(!library.uses(Edition(1)));
        library.substitute(1, Some(pages(&[100, 100])));
        library.replace(pages(&[100, 100]), &[0]);
        assert_eq!(library.edition_of(1), Edition(2));
        library.replace(pages(&[100, 100]), &[1]);
        assert_eq!(library.edition_of(1), Edition(4));
        assert_eq!(library.source_of(1).0, Edition(4));
    }
}
