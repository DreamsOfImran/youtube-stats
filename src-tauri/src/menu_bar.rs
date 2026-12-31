//! Menu bar managers such as Thaw identify an item by its text, and move it to their hidden
//! section whenever that text changes. So the item gets a fixed name, and the count is drawn
//! into its image. See https://github.com/thaw-app/Thaw/blob/main/docs/APP_DEVELOPERS.md

use block2::RcBlock;
use objc2::{rc::Retained, runtime::{AnyObject, Bool}, AnyThread, MainThreadMarker};
use objc2_app_kit::{
    NSAccessibility, NSAttributedStringNSStringDrawing, NSCellImagePosition, NSColor, NSFont, NSFontAttributeName,
    NSForegroundColorAttributeName, NSImage, NSImageCacheMode,
};
use objc2_foundation::{NSAttributedString, NSData, NSDictionary, NSPoint, NSRect, NSSize, NSString};
use tauri::tray::TrayIcon;

/// Never change this: menu bar managers and macOS save the item's place under it.
pub const ITEM_NAME: &str = "com.subscribercounter.menubar.count";
const HEIGHT: f64 = 18.0;
const LOGO: NSSize = NSSize::new(20.0, 14.0);
const GAP: f64 = 4.0;

pub fn show_count(tray: &TrayIcon, count: &str) {
    let count = count.to_owned();
    let _ = tray.with_inner_tray_icon(move |inner| {
        let (Some(item), Some(mtm)) = (inner.ns_status_item(), MainThreadMarker::new()) else { return };
        let Some(button) = item.button(mtm) else { return };
        button.setImage(count_image(&count).as_deref());
        button.setImagePosition(NSCellImagePosition::ImageOnly);
        button.setAccessibilityIdentifier(Some(&NSString::from_str(ITEM_NAME)));
        button.setAccessibilityLabel(Some(&NSString::from_str("YouTube subscribers")));
        let value = NSString::from_str(&count);
        unsafe { button.setAccessibilityValue(Some(&value)) };
    });
    // Resizes tray-icon's click area to the new image width.
    let _ = tray.set_title(None::<&str>);
}

fn count_image(count: &str) -> Option<Retained<NSImage>> {
    let icon = NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(include_bytes!("../icons/youtube.svg")))?;
    let font = NSFont::menuBarFontOfSize(0.0);
    // The logo keeps its own colours, so the text has to follow light and dark menu bars itself.
    let color = NSColor::labelColor();
    let text = unsafe {
        let attributes = NSDictionary::<NSString, AnyObject>::from_slices(
            &[NSFontAttributeName, NSForegroundColorAttributeName],
            &[&**font, &**color],
        );
        NSAttributedString::initWithString_attributes(
            NSAttributedString::alloc(),
            &NSString::from_str(count),
            Some(&attributes),
        )
    };
    let text_size = text.size();
    let draw = RcBlock::new(move |_: NSRect| {
        icon.drawInRect(NSRect::new(NSPoint::new(0.0, (HEIGHT - LOGO.height) / 2.0), LOGO));
        text.drawAtPoint(NSPoint::new(LOGO.width + GAP, (HEIGHT - text_size.height) / 2.0));
        Bool::YES
    });
    let size = NSSize::new(LOGO.width + GAP + text_size.width.ceil(), HEIGHT);
    let image = NSImage::imageWithSize_flipped_drawingHandler(size, false, &draw);
    image.setCacheMode(NSImageCacheMode::Never); // redraw when the menu bar changes appearance
    Some(image)
}
