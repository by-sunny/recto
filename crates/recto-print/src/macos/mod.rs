mod calls;

use crate::compose::Composition;
use crate::control::Control;
use crate::job::{Failure, Interruption, Job, Outcome, SentJob};
use calls::DialogResult;

pub(crate) fn print_with_system_dialog(
    job: &Job,
    control: &Control,
) -> Result<Outcome, Interruption> {
    let composition = Composition::whole(job);
    let document = composition
        .write(&job.document, Vec::new(), &control.silent())
        .map_err(|error| error.into_interruption(Failure::Storage))?;
    match calls::run_dialog(document, &job.title) {
        DialogResult::Finished => Ok(Outcome::Sent(SentJob::default())),
        DialogResult::Closed => Err(Interruption::Cancelled),
        DialogResult::Unavailable => Err(Failure::NoSystemDialog.into()),
    }
}
