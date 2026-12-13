use crate::pdf;
use anyhow::{Result, ensure};
use windows_sys::Win32::{
    Foundation::GlobalFree, Graphics::Gdi::*, Storage::Xps::*, UI::Controls::Dialogs::*,
};
struct Printer {
    dc: HDC,
    active: bool,
}
impl Drop for Printer {
    fn drop(&mut self) {
        unsafe {
            if self.active {
                AbortDoc(self.dc);
            }
            DeleteDC(self.dc);
        }
    }
}
pub fn send(files: &[(pdf::Bytes, usize)], index: usize) -> Result<bool> {
    let counts = files.iter().map(|p| p.1).collect::<Vec<_>>();
    let count: usize = counts.iter().sum();
    ensure!(count <= 65535, "Print a smaller file.");
    // PrintDlgW allocates two global blocks. Release them even if the user cancels.
    unsafe {
        let mut d: PRINTDLGW = std::mem::zeroed();
        d.lStructSize = std::mem::size_of_val(&d) as _;
        d.Flags = PD_RETURNDC | PD_NOSELECTION | PD_USEDEVMODECOPIESANDCOLLATE | PD_HIDEPRINTTOFILE;
        d.nMinPage = 1;
        d.nMaxPage = count as _;
        d.nFromPage = (index + 1) as _;
        d.nToPage = d.nFromPage;
        d.nCopies = 1;
        let ok = PrintDlgW(&mut d);
        let error = CommDlgExtendedError();
        if !d.hDevMode.is_null() {
            GlobalFree(d.hDevMode);
        }
        if !d.hDevNames.is_null() {
            GlobalFree(d.hDevNames);
        }
        if ok == 0 {
            ensure!(error == 0, "Printer selection failed ({error}).");
            return Ok(false);
        }
        let dc = d.hDC;
        ensure!(!dc.is_null(), "Select a printer.");
        let mut job = Printer { dc, active: false };
        let (w, h) = (
            GetDeviceCaps(dc, HORZRES as i32),
            GetDeviceCaps(dc, VERTRES as i32),
        );
        ensure!(w > 0 && h > 0, "The printer has no printable area.");
        let (first, last) = if d.Flags & PD_PAGENUMS != 0 {
            (d.nFromPage as usize, d.nToPage as usize)
        } else {
            (1, count)
        };
        ensure!(
            first > 0 && last >= first && last <= count,
            "Invalid page range."
        );
        let title: Vec<_> = "KamiPDF\0".encode_utf16().collect();
        let mut info: DOCINFOW = std::mem::zeroed();
        info.cbSize = std::mem::size_of_val(&info) as _;
        info.lpszDocName = title.as_ptr();
        ensure!(StartDocW(dc, &info) > 0, "Cannot start the print job.");
        job.active = true;
        for (offset, (doc, p)) in crate::tools::print_order(&counts, first, last)?
            .into_iter()
            .enumerate()
        {
            let i = first + offset;
            let mut im = pdf::render(&files[doc].0, p, (w as f32).min(2500.))?;
            let (iw, ih) = (im.width() as i32, im.height() as i32);
            let factor = (w as f32 / iw as f32).min(h as f32 / ih as f32);
            let (dw, dh) = ((iw as f32 * factor) as i32, (ih as f32 * factor) as i32);
            for p in im.pixels_mut() {
                p.0.swap(0, 2);
            }
            let mut bi: BITMAPINFO = std::mem::zeroed();
            let hdr = &mut bi.bmiHeader;
            hdr.biSize = std::mem::size_of_val(hdr) as _;
            hdr.biWidth = iw;
            hdr.biHeight = -ih;
            hdr.biPlanes = 1;
            hdr.biBitCount = 32;
            ensure!(StartPage(dc) > 0, "Cannot start page {i}.");
            SetStretchBltMode(dc, HALFTONE);
            let lines = StretchDIBits(
                dc,
                (w - dw) / 2,
                (h - dh) / 2,
                dw,
                dh,
                0,
                0,
                iw,
                ih,
                im.as_ptr().cast(),
                &bi,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
            ensure!(
                lines != 0 && lines != -1 && EndPage(dc) > 0,
                "Cannot print page {i}."
            );
        }
        ensure!(EndDoc(dc) > 0, "Cannot complete this print job.");
        job.active = false;
    }
    Ok(true)
}
