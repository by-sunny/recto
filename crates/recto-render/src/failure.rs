#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, thiserror::Error)]
pub enum Failure {
    #[error("the page took too long to draw")]
    TookTooLong,
    #[error("the page needed too much memory")]
    NeededTooMuchMemory,
    #[error("the page is damaged")]
    Damaged,
    #[error("drawing was stopped")]
    Stopped,
}
