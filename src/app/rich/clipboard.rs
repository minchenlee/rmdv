//! What a paste takes from the system's clipboard besides text: files and
//! images. iced reads text only.
//!
//! macOS goes through AppKit. Linux and Windows go through arboard: on
//! Wayland it needs a compositor with the data-control protocol, and asks
//! XWayland otherwise.

use std::path::PathBuf;

/// An image on the clipboard.
pub(in crate::app) enum ClipImage {
    /// A PNG file, saved as it is.
    Png(Vec<u8>),
    /// Pixels, which still have to be made a PNG.
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    Pixels(Pixels),
}

/// Rows of RGBA pixels, 8 bits each.
pub(in crate::app) struct Pixels {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Pixels {
    /// The image as a PNG file. Takes a while for a whole screen, so callers
    /// run it off the UI thread.
    pub(in crate::app) fn into_png(mut self) -> Result<Vec<u8>, String> {
        use image::codecs::png::{CompressionType, FilterType, PngEncoder};
        use image::{ExtendedColorType, ImageEncoder};
        // Windows programs may leave the alpha byte at zero to say it is not
        // used. An image that is invisible all over was not meant to be.
        let unused = self.rgba.chunks_exact(4).all(|p| p[3] == 0);
        let opaque = unused || self.rgba.chunks_exact(4).all(|p| p[3] == 255);
        let color = if opaque {
            let pixels = self.rgba.len() / 4;
            for i in 0..pixels {
                self.rgba.copy_within(i * 4..i * 4 + 3, i * 3);
            }
            self.rgba.truncate(pixels * 3);
            ExtendedColorType::Rgb8
        } else {
            ExtendedColorType::Rgba8
        };
        let mut png = Vec::new();
        PngEncoder::new_with_quality(&mut png, CompressionType::Default, FilterType::Adaptive)
            .write_image(&self.rgba, self.width, self.height, color)
            .map_err(|e| e.to_string())?;
        Ok(png)
    }
}

/// The PNG on the macOS clipboard (a TIFF one converted), if any.
#[cfg(target_os = "macos")]
pub(super) fn clipboard_image() -> Option<ClipImage> {
    use objc2_app_kit::{
        NSBitmapImageFileType, NSBitmapImageRep, NSPasteboard, NSPasteboardTypePNG,
        NSPasteboardTypeTIFF,
    };
    let board = NSPasteboard::generalPasteboard();
    // SAFETY: AppKit's pasteboard type constants are immutable statics.
    let (png, tiff) = unsafe { (NSPasteboardTypePNG, NSPasteboardTypeTIFF) };
    if let Some(data) = board.dataForType(png) {
        return Some(ClipImage::Png(data.to_vec()));
    }
    let data = board.dataForType(tiff)?;
    let rep = NSBitmapImageRep::imageRepWithData(&data)?;
    // SAFETY: an empty property dictionary is valid for PNG output.
    let out = unsafe {
        rep.representationUsingType_properties(
            NSBitmapImageFileType::PNG,
            &objc2_foundation::NSDictionary::new(),
        )
    }?;
    Some(ClipImage::Png(out.to_vec()))
}

/// The image on the clipboard, if any.
#[cfg(not(target_os = "macos"))]
pub(super) fn clipboard_image() -> Option<ClipImage> {
    let image = arboard::Clipboard::new().ok()?.get_image().ok()?;
    Some(ClipImage::Pixels(Pixels {
        width: image.width.try_into().ok()?,
        height: image.height.try_into().ok()?,
        rgba: image.bytes.into_owned(),
    }))
}

/// The files on the macOS clipboard (copied in Finder).
#[cfg(target_os = "macos")]
pub(super) fn clipboard_files() -> Vec<PathBuf> {
    use objc2::{runtime::AnyObject, ClassType};
    use objc2_app_kit::{NSPasteboard, NSPasteboardURLReadingFileURLsOnlyKey};
    use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSURL};
    let classes = NSArray::from_slice(&[NSURL::class()]);
    let yes = NSNumber::new_bool(true);
    let yes: &AnyObject = &yes;
    // SAFETY: the key is an immutable AppKit constant.
    let key = unsafe { NSPasteboardURLReadingFileURLsOnlyKey };
    let options = NSDictionary::from_slices(&[key], &[yes]);
    // SAFETY: the class and option types are the ones the method documents.
    let found = unsafe {
        NSPasteboard::generalPasteboard().readObjectsForClasses_options(&classes, Some(&options))
    };
    found
        .iter()
        .flat_map(|urls| urls.iter())
        .filter_map(|url| url.downcast::<NSURL>().ok())
        // A path, also for the file-reference URLs Finder writes.
        .filter_map(|url| url.path())
        .map(|path| PathBuf::from(path.to_string()))
        .collect()
}

/// The files on the clipboard (copied in a file manager).
#[cfg(not(target_os = "macos"))]
pub(super) fn clipboard_files() -> Vec<PathBuf> {
    arboard::Clipboard::new()
        .and_then(|mut board| board.get().file_list())
        .unwrap_or_default()
}

#[cfg(all(test, not(target_os = "macos")))]
mod tests {
    use super::*;

    /// One test, because they would share the clipboard. It replaces what is
    /// on it, so it runs only when asked for (`-- --ignored`).
    #[test]
    #[ignore = "uses the system's clipboard"]
    fn system_clipboard_gives_images_and_files() {
        let mut board = arboard::Clipboard::new().expect("a clipboard");
        let rgba = vec![255, 0, 0, 255, 0, 0, 255, 255];
        board
            .set_image(arboard::ImageData {
                width: 2,
                height: 1,
                bytes: rgba.clone().into(),
            })
            .unwrap();
        assert!(clipboard_files().is_empty());
        let Some(ClipImage::Pixels(image)) = clipboard_image() else {
            panic!("no image");
        };
        assert_eq!((image.width, image.height, image.rgba), (2, 1, rgba));

        let file = std::env::temp_dir().join(format!("rmdv 剪貼 {}.zip", std::process::id()));
        std::fs::write(&file, b"zip").unwrap();
        // On Windows arboard adds the files to what is there.
        board.clear().unwrap();
        board.set().file_list(&[&file]).unwrap();
        let files = clipboard_files();
        assert_eq!(files.len(), 1, "{files:?}");
        assert_eq!(files[0].file_name(), file.file_name());
        assert!(files[0].is_file(), "{files:?}");
        assert!(clipboard_image().is_none());
        let _ = std::fs::remove_file(&file);

        board.set_text("text").unwrap();
        assert!(clipboard_files().is_empty());
        assert!(clipboard_image().is_none());
    }
}
