use anyhow::{Context, Result, ensure};
use std::{
    path::{Path, PathBuf},
    sync::mpsc::Receiver,
    time::Duration,
};
use windows::{
    Win32::{Devices::ImageAcquisition::*, Foundation::HWND, Media::Speech::*, System::Com::*},
    core::{BSTR, PCWSTR},
};

struct Apartment;
impl Apartment {
    fn start() -> Result<Self> {
        // This thread owns the COM apartment and all interfaces created below.
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        }
        Ok(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

pub fn speak(text: &str, cancel: Receiver<()>) -> Result<()> {
    ensure!(!text.trim().is_empty(), "No text. Try OCR first.");
    let _apartment = Apartment::start()?;
    let wide = text
        .replace('\0', " ")
        .encode_utf16()
        .chain([0])
        .collect::<Vec<_>>();
    unsafe {
        let voice: ISpVoice = CoCreateInstance(&SpVoice, None, CLSCTX_INPROC_SERVER)
            .context("Check Windows speech settings.")?;
        voice.Speak(
            PCWSTR(wide.as_ptr()),
            (SPF_ASYNC.0 | SPF_IS_NOT_XML.0) as u32,
            None,
        )?;
        loop {
            let mut state = SPVOICESTATUS::default();
            voice.GetStatus(&mut state, std::ptr::null_mut())?;
            if state.dwRunningState == SPRS_DONE.0 as u32 {
                break;
            }
            if !matches!(
                cancel.recv_timeout(Duration::from_millis(80)),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout)
            ) {
                voice.Speak(PCWSTR::null(), SPF_PURGEBEFORESPEAK.0 as u32, None)?;
                break;
            }
        }
    }
    Ok(())
}

pub fn acquire(file: &Path) -> Result<Vec<PathBuf>> {
    let _apartment = Apartment::start()?;
    ensure!(!file.try_exists()?, "Choose a new file name for the scan.");
    let dir = file
        .parent()
        .context("Choose the output folder.")?
        .canonicalize()?;
    let folder = BSTR::from(file.parent().unwrap().to_string_lossy().as_ref());
    let name = BSTR::from(
        file.file_stem()
            .context("Enter a name.")?
            .to_string_lossy()
            .as_ref(),
    );
    let mut paths = vec![];
    unsafe {
        let manager: IWiaDevMgr2 = CoCreateInstance(&WiaDevMgr2, None, CLSCTX_LOCAL_SERVER)
            .context("Check Windows Image Acquisition.")?;
        let mut count = 0;
        let mut items = std::ptr::null_mut();
        let mut item = None;
        let result = manager.GetImageDlg(
            WIA_DEVICE_DIALOG_USE_COMMON_UI as i32,
            &BSTR::new(),
            HWND::default(),
            &folder,
            &name,
            &mut count,
            &mut items,
            &mut item,
        );
        // WIA can return completed pages even when the user cancels. Each BSTR
        // owns its allocation. Release the array separately with the COM allocator.
        if !items.is_null() {
            for i in 0..count.max(0) as usize {
                let path = items.add(i).read();
                paths.push(PathBuf::from(path.to_string()));
            }
            CoTaskMemFree(Some(items.cast()));
        }
        result.context("Cannot acquire an image. Check the scanner and Windows driver.")?;
    }
    for path in &paths {
        ensure!(
            path.canonicalize()?.parent() == Some(dir.as_path()),
            "Check the image in the scanner output folder."
        );
    }
    Ok(paths)
}
