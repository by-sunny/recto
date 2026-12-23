use recto_render::{Duties, examine_structure};

const DUTIES: Duties = Duties {
    examine: examine_structure,
    read: |document| {
        let mut calls = 0_u8;
        Box::new(move |page| {
            calls += 1;
            match page {
                0 => vec![document.page_count() as u8, calls],
                1 => endless_letters(),
                _ => panic!("this page cannot be read"),
            }
        })
    },
};

fn endless_letters() -> Vec<u8> {
    let mut kept = Vec::new();
    loop {
        kept.push(vec![7_u8; 16 * 1024 * 1024]);
    }
}

fn main() {
    recto_render::initialize_for(DUTIES);
}
