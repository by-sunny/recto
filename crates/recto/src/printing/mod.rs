pub mod choices;
pub mod habits;
pub mod office;
pub mod pictures;
pub mod sheets;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PrintControl {
    Printers,
    Papers,
    Back,
    Listed(usize),
    FewerCopies,
    MoreCopies,
    Pages(usize),
    Orientation(usize),
    FitToPaper,
    Smaller,
    Larger,
    DoubleSided,
    Grayscale,
    PreviousSheet,
    NextSheet,
    Cancel,
    Start,
    Stop,
}
