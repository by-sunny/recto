use crate::control::Control;
use crate::job::{Failure, Interruption, Job, Outcome};
use crate::printer::{Printer, Settings};

pub use platform::OwnerWindow;

pub fn print_with_system_dialog(
    job: &Job,
    owner: &OwnerWindow,
    control: &Control,
) -> Result<Outcome, Failure> {
    platform::print_with_system_dialog(job, owner, control).or_else(Interruption::into_result)
}

pub fn installed_printers(control: &Control) -> Result<Vec<Printer>, Failure> {
    listed(platform::installed_printers(control))
}

pub fn nearby_printers(control: &Control) -> Result<Vec<Printer>, Failure> {
    listed(platform::nearby_printers(control))
}

pub fn connect_printer(printer: &Printer, control: &Control) -> Result<Option<Printer>, Failure> {
    match platform::connect_printer(printer, control) {
        Ok(printer) => Ok(Some(printer)),
        Err(Interruption::Cancelled) => Ok(None),
        Err(Interruption::Failed(failure)) => Err(failure),
    }
}

pub fn print(
    job: &Job,
    printer: &Printer,
    settings: &Settings,
    control: &Control,
) -> Result<Outcome, Failure> {
    platform::print(job, printer, settings, control).or_else(Interruption::into_result)
}

fn listed(result: Result<Vec<Printer>, Interruption>) -> Result<Vec<Printer>, Failure> {
    match result {
        Ok(printers) => Ok(printers),
        Err(Interruption::Cancelled) => Ok(Vec::new()),
        Err(Interruption::Failed(failure)) => Err(failure),
    }
}

#[cfg(unix)]
mod own_dialog {
    use super::{Control, Interruption, Job, Outcome, Printer, Settings};
    use crate::cups::PrintService;

    pub(crate) fn installed_printers(control: &Control) -> Result<Vec<Printer>, Interruption> {
        PrintService::of_this_computer()?.printers(control)
    }

    pub(crate) fn nearby_printers(control: &Control) -> Result<Vec<Printer>, Interruption> {
        crate::cups::nearby_printers(control)
    }

    pub(crate) fn connect_printer(
        printer: &Printer,
        control: &Control,
    ) -> Result<Printer, Interruption> {
        PrintService::of_this_computer()?.connect(printer, control)
    }

    pub(crate) fn print(
        job: &Job,
        printer: &Printer,
        settings: &Settings,
        control: &Control,
    ) -> Result<Outcome, Interruption> {
        PrintService::of_this_computer()?.print(job, printer, settings, control)
    }
}

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
mod platform {
    use super::{Control, Interruption, Job, Outcome};
    use crate::portal::{self, Bus};
    use ashpd::WindowIdentifier;
    use raw_window_handle::{HasDisplayHandle, HasWindowHandle};
    use std::sync::Arc;

    pub(crate) use super::own_dialog::{
        connect_printer, installed_printers, nearby_printers, print,
    };

    #[derive(Debug, Clone, Default)]
    pub struct OwnerWindow(Option<Arc<WindowIdentifier>>);

    impl OwnerWindow {
        pub fn of(window: &(impl HasWindowHandle + HasDisplayHandle)) -> Self {
            let handle = window.window_handle().ok().map(|handle| handle.as_raw());
            let display = window.display_handle().ok().map(|handle| handle.as_raw());
            Self(handle.and_then(|handle| {
                async_io::block_on(WindowIdentifier::from_raw_handle(&handle, display.as_ref()))
                    .map(Arc::new)
            }))
        }
    }

    pub(crate) fn print_with_system_dialog(
        job: &Job,
        owner: &OwnerWindow,
        control: &Control,
    ) -> Result<Outcome, Interruption> {
        let owner = owner
            .0
            .as_ref()
            .map(|identifier| identifier.to_string())
            .unwrap_or_default();
        portal::print(job, &owner, control, &Bus::default())
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use super::{Control, Interruption, Job, Outcome};
    use raw_window_handle::{HasDisplayHandle, HasWindowHandle};

    pub(crate) use super::own_dialog::{
        connect_printer, installed_printers, nearby_printers, print,
    };

    #[derive(Debug, Clone, Copy, Default)]
    pub struct OwnerWindow(());

    impl OwnerWindow {
        pub fn of(_window: &(impl HasWindowHandle + HasDisplayHandle)) -> Self {
            Self(())
        }
    }

    #[cfg(feature = "system-dialogs")]
    pub(crate) fn print_with_system_dialog(
        job: &Job,
        _owner: &OwnerWindow,
        control: &Control,
    ) -> Result<Outcome, Interruption> {
        crate::macos::print_with_system_dialog(job, control)
    }

    #[cfg(not(feature = "system-dialogs"))]
    pub(crate) fn print_with_system_dialog(
        _job: &Job,
        _owner: &OwnerWindow,
        _control: &Control,
    ) -> Result<Outcome, Interruption> {
        Err(super::Failure::NoSystemDialog.into())
    }
}

#[cfg(windows)]
mod platform {
    use super::{Control, Failure, Interruption, Job, Outcome, Printer, Settings};
    use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawWindowHandle};

    #[derive(Debug, Clone, Copy, Default)]
    pub struct OwnerWindow(isize);

    impl OwnerWindow {
        pub fn of(window: &(impl HasWindowHandle + HasDisplayHandle)) -> Self {
            match window.window_handle().map(|handle| handle.as_raw()) {
                Ok(RawWindowHandle::Win32(handle)) => Self(handle.hwnd.get()),
                _ => Self::default(),
            }
        }
    }

    #[cfg(feature = "system-dialogs")]
    pub(crate) fn print_with_system_dialog(
        job: &Job,
        owner: &OwnerWindow,
        control: &Control,
    ) -> Result<Outcome, Interruption> {
        crate::windows::print_with_system_dialog(job, owner.0, control)
    }

    #[cfg(not(feature = "system-dialogs"))]
    pub(crate) fn print_with_system_dialog(
        _job: &Job,
        _owner: &OwnerWindow,
        _control: &Control,
    ) -> Result<Outcome, Interruption> {
        Err(Failure::NoSystemDialog.into())
    }

    pub(crate) fn installed_printers(_control: &Control) -> Result<Vec<Printer>, Interruption> {
        Err(Failure::NoPrintService.into())
    }

    pub(crate) fn nearby_printers(_control: &Control) -> Result<Vec<Printer>, Interruption> {
        Ok(Vec::new())
    }

    pub(crate) fn connect_printer(
        _printer: &Printer,
        _control: &Control,
    ) -> Result<Printer, Interruption> {
        Err(Failure::NoPrintService.into())
    }

    pub(crate) fn print(
        _job: &Job,
        _printer: &Printer,
        _settings: &Settings,
        _control: &Control,
    ) -> Result<Outcome, Interruption> {
        Err(Failure::NoPrintService.into())
    }
}
