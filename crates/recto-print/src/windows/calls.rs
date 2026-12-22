#![expect(
    unsafe_code,
    reason = "Windows offers its print dialog and its printer drawing only as C functions"
)]

use crate::pages::{PageRanges, Pages};
use crate::raster::{Device, Tile, Tone, row_length};
use std::iter::once;
use std::mem::{ManuallyDrop, offset_of, size_of};
use std::path::Path;
use windows::Win32::Foundation::{
    ERROR_CANCELLED, ERROR_INVALID_PRINTER_NAME, ERROR_PRINT_CANCELLED, GlobalFree, HGLOBAL, HWND,
    WIN32_ERROR,
};
#[cfg(test)]
use windows::Win32::Graphics::Gdi::CreateDCW;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteDC, GDI_ERROR, GetDeviceCaps,
    HALFTONE, HDC, HORZRES, LOGPIXELSX, LOGPIXELSY, PHYSICALHEIGHT, PHYSICALOFFSETX,
    PHYSICALOFFSETY, PHYSICALWIDTH, RGBQUAD, SRCCOPY, SetBrushOrgEx, SetStretchBltMode,
    StretchDIBits, VERTRES,
};
use windows::Win32::Storage::Xps::{AbortDoc, DOCINFOW, EndDoc, EndPage, StartDocW, StartPage};
use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
};
use windows::Win32::UI::Controls::Dialogs::{
    PD_ALLPAGES, PD_HIDEPRINTTOFILE, PD_NOCURRENTPAGE, PD_NOSELECTION, PD_PAGENUMS,
    PD_RESULT_PRINT, PD_RETURNDC, PD_USEDEVMODECOPIESANDCOLLATE, PRINTDLGEXW, PRINTPAGERANGE,
    PrintDlgExW, START_PAGE_GENERAL,
};
use windows::core::{Error, PCWSTR};

const MOST_RANGES: usize = 32;
const GRAY_STEPS: usize = 256;
const STOPPED_BY_APPLICATION: i32 = -2;
const STOPPED_BY_USER: i32 = -3;
const PRINT_SERVICE_STOPPED: WIN32_ERROR = WIN32_ERROR(1722);

pub(super) struct Question {
    pub owner: isize,
    pub page_count: usize,
}

pub(super) struct Answer {
    pub device: PrintingDevice,
    pub pages: Pages,
}

#[derive(Debug)]
pub(super) enum CallError {
    Cancelled,
    PrinterGone,
    NoPrintService,
    NoDialog(String),
    Failed(String),
}

pub(super) struct PrintingDevice(HDC);

pub(super) struct RunningJob<'a> {
    device: &'a PrintingDevice,
    finished: bool,
}

struct SharedMemory(HGLOBAL);

struct ComApartment;

#[repr(C)]
struct BitmapDescription {
    header: BITMAPINFOHEADER,
    colors: [RGBQUAD; GRAY_STEPS],
}

const _: () = assert!(offset_of!(BitmapDescription, colors) == offset_of!(BITMAPINFO, bmiColors));

impl Drop for PrintingDevice {
    fn drop(&mut self) {
        let _ = unsafe { DeleteDC(self.0) };
    }
}

impl Drop for SharedMemory {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            let _ = unsafe { GlobalFree(Some(self.0)) };
        }
    }
}

impl ComApartment {
    fn enter() -> Option<Self> {
        let mode = COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE;
        unsafe { CoInitializeEx(None, mode) }
            .is_ok()
            .then_some(Self)
    }
}

impl Drop for ComApartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

pub(super) fn ask(question: &Question) -> Result<Option<Answer>, CallError> {
    let _apartment = ComApartment::enter();
    let last_page = u32::try_from(question.page_count)
        .unwrap_or(u32::MAX)
        .max(1);
    let mut ranges = [PRINTPAGERANGE::default(); MOST_RANGES];
    ranges[0] = PRINTPAGERANGE {
        nFromPage: 1,
        nToPage: last_page,
    };
    let mut dialog = Box::new(PRINTDLGEXW {
        lStructSize: size_of::<PRINTDLGEXW>() as u32,
        hwndOwner: HWND(question.owner as *mut _),
        Flags: PD_RETURNDC
            | PD_USEDEVMODECOPIESANDCOLLATE
            | PD_ALLPAGES
            | PD_NOSELECTION
            | PD_NOCURRENTPAGE
            | PD_HIDEPRINTTOFILE,
        nPageRanges: 1,
        nMaxPageRanges: MOST_RANGES as u32,
        lpPageRanges: ranges.as_mut_ptr(),
        nMinPage: 1,
        nMaxPage: last_page,
        nCopies: 1,
        lpCallback: ManuallyDrop::new(None),
        nStartPage: START_PAGE_GENERAL,
        ..Default::default()
    });
    let shown = unsafe { PrintDlgExW(&mut *dialog) };
    let _settings = SharedMemory(dialog.hDevMode);
    let _names = SharedMemory(dialog.hDevNames);
    let (handle, flags) = (dialog.hDC, dialog.Flags);
    let device = (!handle.is_invalid()).then_some(handle).map(PrintingDevice);
    shown.map_err(|error| CallError::NoDialog(error.message()))?;
    if dialog.dwResultAction != PD_RESULT_PRINT {
        return Ok(None);
    }
    let device = device.ok_or(CallError::PrinterGone)?;
    let pages = if flags.contains(PD_PAGENUMS) {
        let count = (dialog.nPageRanges as usize).min(MOST_RANGES);
        Pages::Ranges(PageRanges::from_indices(ranges[..count].iter().map(
            |range| {
                let index = |page: u32| page.saturating_sub(1) as usize;
                index(range.nFromPage)..=index(range.nToPage)
            },
        )))
    } else {
        Pages::All
    };
    Ok(Some(Answer { device, pages }))
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16()
        .map(|unit| if unit == 0 { u16::from(b' ') } else { unit })
        .chain(once(0))
        .collect()
}

fn failure_of(result: i32) -> CallError {
    if matches!(result, STOPPED_BY_APPLICATION | STOPPED_BY_USER) {
        return CallError::Cancelled;
    }
    let error = Error::from_thread();
    let is = |code: WIN32_ERROR| error.code() == code.to_hresult();
    if is(ERROR_CANCELLED) || is(ERROR_PRINT_CANCELLED) {
        CallError::Cancelled
    } else if is(ERROR_INVALID_PRINTER_NAME) {
        CallError::PrinterGone
    } else if is(PRINT_SERVICE_STOPPED) {
        CallError::NoPrintService
    } else if error.code().is_ok() {
        CallError::Failed("the printer driver gave no reason".to_owned())
    } else {
        CallError::Failed(error.message())
    }
}

impl PrintingDevice {
    #[cfg(test)]
    pub fn named(printer: &str) -> Option<Self> {
        let name = wide(printer);
        let device = unsafe {
            CreateDCW(
                windows::core::w!("WINSPOOL"),
                PCWSTR(name.as_ptr()),
                PCWSTR::null(),
                None,
            )
        };
        (!device.is_invalid()).then_some(Self(device))
    }

    pub fn shape(&self) -> Device {
        let ask = |index| unsafe { GetDeviceCaps(Some(self.0), index) };
        Device {
            width: ask(PHYSICALWIDTH),
            height: ask(PHYSICALHEIGHT),
            left_offset: ask(PHYSICALOFFSETX),
            top_offset: ask(PHYSICALOFFSETY),
            printable_width: ask(HORZRES),
            printable_height: ask(VERTRES),
            horizontal_resolution: ask(LOGPIXELSX),
            vertical_resolution: ask(LOGPIXELSY),
        }
    }

    pub fn start(&self, title: &str, file: Option<&Path>) -> Result<RunningJob<'_>, CallError> {
        let title = wide(title);
        let file = file.map(|file| wide(&file.to_string_lossy()));
        let description = DOCINFOW {
            cbSize: size_of::<DOCINFOW>() as i32,
            lpszDocName: PCWSTR(title.as_ptr()),
            lpszOutput: file
                .as_ref()
                .map_or(PCWSTR::null(), |file| PCWSTR(file.as_ptr())),
            ..Default::default()
        };
        succeeded(unsafe { StartDocW(self.0, &description) })?;
        unsafe {
            SetStretchBltMode(self.0, HALFTONE);
            let _ = SetBrushOrgEx(self.0, 0, 0, None);
        }
        Ok(RunningJob {
            device: self,
            finished: false,
        })
    }
}

impl RunningJob<'_> {
    pub fn start_page(&self) -> Result<(), CallError> {
        succeeded(unsafe { StartPage(self.device.0) })
    }

    pub fn end_page(&self) -> Result<(), CallError> {
        succeeded(unsafe { EndPage(self.device.0) })
    }

    pub fn finish(mut self) -> Result<(), CallError> {
        self.finished = true;
        succeeded(unsafe { EndDoc(self.device.0) })
    }

    pub fn draw(&self, tile: &Tile) -> Result<(), CallError> {
        let (Ok(width), Ok(height)) = (usize::try_from(tile.width), usize::try_from(tile.height))
        else {
            return Ok(());
        };
        if row_length(width, tile.tone).checked_mul(height) != Some(tile.bottom_up_rows.len()) {
            return Err(CallError::Failed(
                "a picture has the wrong length".to_owned(),
            ));
        }
        let description = describe_bitmap(tile);
        let target = tile.target;
        let drawn = unsafe {
            StretchDIBits(
                self.device.0,
                target.left,
                target.top,
                target.width,
                target.height,
                0,
                0,
                tile.width,
                tile.height,
                Some(tile.bottom_up_rows.as_ptr().cast()),
                (&raw const description).cast::<BITMAPINFO>(),
                DIB_RGB_COLORS,
                SRCCOPY,
            )
        };
        if drawn == 0 || drawn == GDI_ERROR {
            Err(failure_of(0))
        } else {
            Ok(())
        }
    }
}

impl Drop for RunningJob<'_> {
    fn drop(&mut self) {
        if !self.finished {
            unsafe { AbortDoc(self.device.0) };
        }
    }
}

fn succeeded(result: i32) -> Result<(), CallError> {
    if result > 0 {
        Ok(())
    } else {
        Err(failure_of(result))
    }
}

fn describe_bitmap(tile: &Tile) -> BitmapDescription {
    let mut colors = [RGBQUAD::default(); GRAY_STEPS];
    for (step, color) in colors.iter_mut().enumerate() {
        let level = step as u8;
        *color = RGBQUAD {
            rgbBlue: level,
            rgbGreen: level,
            rgbRed: level,
            rgbReserved: 0,
        };
    }
    BitmapDescription {
        header: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: tile.width,
            biHeight: tile.height,
            biPlanes: 1,
            biBitCount: match tile.tone {
                Tone::Gray => 8,
                Tone::Color => 24,
            },
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        colors,
    }
}
