//! Words and their positions, read by the PDF engine that ships with macOS.
use super::Problem;
use objc2::{AnyThread, rc::autoreleasepool};
use objc2_foundation::{NSData, NSRange, NSString};
use objc2_pdf_kit::PDFDocument;

const PAGES: usize = 200;

/// `y` grows downwards, like reading order.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Word {
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub height: f64,
    /// Its place in the reading order of the page.
    pub order: usize,
}

pub(super) fn pages(data: &[u8], password: Option<&str>) -> Result<Vec<Vec<Word>>, Problem> {
    let broken = || Problem::Unreadable("The PDF is damaged.".into());
    autoreleasepool(|_| unsafe {
        let data = NSData::with_bytes(data);
        let document = PDFDocument::initWithData(PDFDocument::alloc(), &data).ok_or_else(broken)?;
        if document.isLocked()
            && !password.is_some_and(|p| document.unlockWithPassword(&NSString::from_str(p)))
        {
            return Err(Problem::Locked);
        }
        let count = document.pageCount();
        if count > PAGES {
            return Err(Problem::Unreadable("The PDF is too long.".into()));
        }
        (0..count)
            .map(|index| {
                let page = document.pageAtIndex(index).ok_or_else(broken)?;
                let text = page.string().map(|s| s.to_string()).unwrap_or_default();
                let mut words = vec![];
                // PDFKit counts in UTF-16 units.
                let mut offset = 0;
                for piece in text.split_inclusive(char::is_whitespace) {
                    let word = piece.trim_end();
                    let length = word.encode_utf16().count();
                    if length > 0
                        && let Some(found) = page.selectionForRange(NSRange::new(offset, length))
                    {
                        let bounds = found.boundsForPage(&page);
                        words.push(Word {
                            text: word.to_owned(),
                            x: bounds.origin.x,
                            y: -(bounds.origin.y + bounds.size.height / 2.),
                            height: bounds.size.height,
                            order: words.len(),
                        });
                    }
                    offset += piece.encode_utf16().count();
                }
                Ok(words)
            })
            .collect()
    })
}
