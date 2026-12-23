//! The link as a QR code.

use std::fmt::Write as _;

use qrcodegen::{QrCode, QrCodeEcc};

/// The dark squares as one SVG path, and how many squares wide the code is.
pub fn draw(text: &str) -> Option<(String, i32)> {
    let code = QrCode::encode_text(text, QrCodeEcc::Medium).ok()?;
    let mut path = String::new();
    for y in 0..code.size() {
        let mut x = 0;
        while x < code.size() {
            let run = (x..code.size())
                .take_while(|x| code.get_module(*x, y))
                .count();
            let run = i32::try_from(run).ok()?;
            if run > 0 {
                write!(path, "M{x} {y}h{run}v1h-{run}z").ok()?;
            }
            x += run + 1;
        }
    }
    Some((path, code.size()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_fits_into_a_small_code() {
        let (path, size) = draw(&format!("https://tailzap.com/#{}", "x".repeat(47))).unwrap();
        assert!(size <= 37, "{size} squares");
        assert!(path.starts_with("M0 0h7v1h-7z"), "the corner mark");
    }
}
