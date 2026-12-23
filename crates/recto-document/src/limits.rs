pub const LONGEST_TITLE: usize = 1_000;
pub const LONGEST_ADDRESS: usize = 8_192;
pub(crate) const LONGEST_METADATA: usize = 4_000;
pub(crate) const MOST_OUTLINE_ITEMS: usize = 50_000;
pub(crate) const MOST_LINKS_ON_A_PAGE: usize = 20_000;
pub(crate) const MOST_NAMED_DESTINATIONS: usize = 200_000;

const MOST_OUTLINE_BYTES: usize = 64 << 20;
const MOST_LINK_BYTES: usize = 16 << 20;
const MOST_DESTINATION_BYTES: usize = 64 << 20;
const MOST_ENTRIES_PER_RESULT: usize = 4;

pub(crate) struct Allowance {
    results: usize,
    entries: usize,
    bytes: usize,
}

impl Allowance {
    pub fn for_outline() -> Self {
        Self::new(MOST_OUTLINE_ITEMS, MOST_OUTLINE_BYTES)
    }

    pub fn for_links() -> Self {
        Self::new(MOST_LINKS_ON_A_PAGE, MOST_LINK_BYTES)
    }

    pub fn for_destinations() -> Self {
        Self::new(MOST_NAMED_DESTINATIONS, MOST_DESTINATION_BYTES)
    }

    fn new(results: usize, bytes: usize) -> Self {
        Self {
            results,
            entries: results * MOST_ENTRIES_PER_RESULT,
            bytes,
        }
    }

    pub fn visit(&mut self, bytes: usize) -> bool {
        spend(&mut self.entries, 1) && self.read(bytes)
    }

    pub fn read(&mut self, bytes: usize) -> bool {
        spend(&mut self.bytes, bytes)
    }

    pub fn keep(&mut self) -> bool {
        spend(&mut self.results, 1)
    }
}

fn spend(rest: &mut usize, amount: usize) -> bool {
    match rest.checked_sub(amount) {
        Some(left) => {
            *rest = left;
            true
        }
        None => {
            *rest = 0;
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_allowance_that_was_exceeded_stays_empty() {
        let mut allowance = Allowance::new(2, 100);
        assert!(allowance.visit(60) && allowance.keep());
        assert!(!allowance.read(60));
        assert!(!allowance.read(1));
        assert!(allowance.keep() && !allowance.keep());
    }
}
