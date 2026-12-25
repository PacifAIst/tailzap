// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! What two pages say to each other about files.
//!
//! One side offers a file. Nothing is sent before the other side wants it. Then pieces follow on a
//! channel of their own, each with its place in the file. The receiver says from time to time how
//! much it has. If a piece is lost on the way, it asks for the rest again from there.

/// The largest file, in bytes. Browsers keep it in memory until it is saved.
pub const LARGEST: u64 = 1 << 30;
/// How many bytes of a file fit into one piece. Every browser takes messages of this size.
pub const PIECE: usize = 32 * 1_024;

/// The first bytes of these messages.
const OFFER: u8 = 6;
const WANT: u8 = 7;
const HAVE: u8 = 8;
const STOP: u8 = 9;

/// A message about a file. Its number is even if it comes from the first person in the room, and odd
/// otherwise.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Note {
    /// I have a file for you.
    Offer {
        /// Its number.
        id: u32,
        /// How many bytes it has.
        size: u64,
        /// What it is called.
        name: String,
    },
    /// Send me the file, from this place on.
    Want {
        /// Its number.
        id: u32,
        /// 0 for all of it.
        from: u64,
    },
    /// Everything before this place has arrived.
    Have {
        /// Its number.
        id: u32,
        /// The size of the file, once it is complete.
        upto: u64,
    },
    /// No, or not any more. Both sides can say this.
    Stop {
        /// Its number.
        id: u32,
    },
}

impl Note {
    /// As a message for the other page.
    #[must_use]
    pub fn pack(&self) -> Vec<u8> {
        let head = |kind: u8, id: &u32| [&[kind], id.to_le_bytes().as_slice()].concat();
        match self {
            Self::Offer { id, size, name } => [
                head(OFFER, id).as_slice(),
                &size.to_le_bytes(),
                name.as_bytes(),
            ]
            .concat(),
            Self::Want { id, from } => [head(WANT, id).as_slice(), &from.to_le_bytes()].concat(),
            Self::Have { id, upto } => [head(HAVE, id).as_slice(), &upto.to_le_bytes()].concat(),
            Self::Stop { id } => head(STOP, id),
        }
    }

    /// Reads a message. Returns nothing if it is about something else, or makes no sense.
    #[must_use]
    pub fn unpack(message: &[u8]) -> Option<Self> {
        let (kind, rest) = message.split_first()?;
        if !(OFFER..=STOP).contains(kind) {
            return None;
        }
        let (id, rest) = rest.split_first_chunk()?;
        let id = u32::from_le_bytes(*id);
        if *kind == STOP {
            return rest.is_empty().then_some(Self::Stop { id });
        }
        let (place, rest) = rest.split_first_chunk()?;
        let place = u64::from_le_bytes(*place);
        match *kind {
            OFFER => Some(Self::Offer {
                id,
                size: place,
                name: String::from_utf8(rest.to_vec()).ok()?,
            }),
            WANT if rest.is_empty() => Some(Self::Want { id, from: place }),
            HAVE if rest.is_empty() => Some(Self::Have { id, upto: place }),
            _ => None,
        }
    }
}

/// Writes a piece of a file: its number, its place, and its bytes.
#[must_use]
pub fn piece(id: u32, at: u64, bytes: &[u8]) -> Vec<u8> {
    [id.to_le_bytes().as_slice(), &at.to_le_bytes(), bytes].concat()
}

/// Reads a piece of a file.
#[must_use]
pub fn read_piece(message: &[u8]) -> Option<(u32, u64, &[u8])> {
    let (id, rest) = message.split_first_chunk()?;
    let (at, bytes) = rest.split_first_chunk()?;
    Some((u32::from_le_bytes(*id), u64::from_le_bytes(*at), bytes))
}

/// A name that is safe to show and to save under: no folders, and no characters that are invisible or
/// turn the text around, because `exe.jpg` could be `gpj.exe` then.
#[must_use]
pub fn clean(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let hidden = |c: char| {
        c.is_control()
            || matches!(c,
                '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
                | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{fff9}'..='\u{fffb}' | '\u{e0000}'..='\u{e007f}')
    };
    let visible: String = last
        .chars()
        .filter(|c| !hidden(*c))
        .map(|c| if "<>:\"|?*".contains(c) { '_' } else { c })
        .collect();
    let name = visible.trim_matches(|c: char| c == '.' || c.is_whitespace());
    if name.is_empty() {
        return "file".to_owned();
    }
    // Long names lose their middle, never their ending.
    let count = name.chars().count();
    if count <= 100 {
        return name.to_owned();
    }
    let start: String = name.chars().take(60).collect();
    let end: String = name.chars().skip(count - 36).collect();
    format!("{start}...{end}")
}

/// The ending of a name, in small letters.
fn ending(name: &str) -> String {
    name.rsplit_once('.')
        .map(|(_, ending)| ending.to_lowercase())
        .unwrap_or_default()
}

/// Whether opening a file with this name can start a program.
#[must_use]
pub fn can_run(name: &str) -> bool {
    const ENDINGS: &str = "apk app appimage bat bin cmd com command cpl deb dll dmg docm exe gadget hta \
        htm html img inf ins iso jar jnlp js jse lnk mht mhtml mjs msc msi msix msp ocx one osx php pif \
        pkg ps1 pptm py rb reg rpm run scf scr sh svg swf url vb vbe vbs vhd vhdx ws wsf wsh xapk xht \
        xhtml xll xlsm";
    let ending = ending(name);
    ENDINGS.split_whitespace().any(|risky| risky == ending)
}

/// The type of a picture that every browser can show, by its name. Drawings that can contain programs
/// are not among them.
#[must_use]
pub fn picture(name: &str) -> Option<&'static str> {
    Some(match ending(name).as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        _ => return None,
    })
}

/// Something that a browser can play.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Playable {
    /// Of this type.
    Film(&'static str),
    /// Of this type.
    Sound(&'static str),
}

/// Whether a file is a film or a sound that browsers may be able to play, by its name.
#[must_use]
pub fn playable(name: &str) -> Option<Playable> {
    use Playable::{Film, Sound};
    Some(match ending(name).as_str() {
        // Films from an iPhone are called MOV, and the same inside.
        "mp4" | "m4v" | "mov" => Film("video/mp4"),
        "webm" | "mkv" => Film("video/webm"),
        "3gp" => Film("video/3gpp"),
        "mp3" => Sound("audio/mpeg"),
        "m4a" | "m4b" => Sound("audio/mp4"),
        "aac" => Sound("audio/aac"),
        "ogg" | "oga" | "opus" => Sound("audio/ogg"),
        "wav" => Sound("audio/wav"),
        "flac" => Sound("audio/flac"),
        "weba" => Sound("audio/webm"),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn films_and_sounds_are_known_by_their_names() {
        for (name, kind) in [
            ("Beach.MP4", Some(Playable::Film("video/mp4"))),
            ("IMG_0042.MOV", Some(Playable::Film("video/mp4"))),
            ("song.mp3", Some(Playable::Sound("audio/mpeg"))),
            ("voice note.opus", Some(Playable::Sound("audio/ogg"))),
            ("song.mp3.exe", None),
            ("mp3", None),
            ("page.html", None),
        ] {
            assert_eq!(playable(name), kind, "{name}");
        }
    }

    #[test]
    fn notes_come_back_as_they_were() {
        for note in [
            Note::Offer {
                id: 7,
                size: 1 << 40,
                name: "Fotos de la playa ☀️.zip".to_owned(),
            },
            Note::Want {
                id: 7,
                from: 65_536,
            },
            Note::Have { id: 0, upto: 9 },
            Note::Stop { id: u32::MAX },
        ] {
            assert_eq!(Note::unpack(&note.pack()), Some(note));
        }
        assert_eq!(
            read_piece(&piece(3, 99, b"abc")),
            Some((3, 99, &b"abc"[..]))
        );
        assert_eq!(read_piece(&[1; 11]), None);
    }

    #[test]
    fn names_can_not_fool_anyone() {
        for (name, clean_name) in [
            ("beach.jpg", "beach.jpg"),
            ("../../etc/passwd", "passwd"),
            ("C:\\Windows\\notepad.exe", "notepad.exe"),
            // Shown as "photoexe.jpg".
            ("photo\u{202e}gpj.exe", "photogpj.exe"),
            ("a\u{200b}b\u{0}c\n.txt", "abc.txt"),
            ("con:stream?.txt", "con_stream_.txt"),
            (" .hidden. ", "hidden"),
            ("...", "file"),
            ("", "file"),
            ("Año nuevo 🎆.png", "Año nuevo 🎆.png"),
        ] {
            assert_eq!(clean(name), clean_name);
        }
        let long = clean(&format!("{}.pdf", "é".repeat(400)));
        assert!(long.chars().count() < 100 && long.ends_with("é.pdf"));
    }

    #[test]
    fn programs_and_pictures_are_told_apart() {
        for name in ["a.exe", "b.APK", "c.pdf.js", "d.html", "e.svg", "f.xlsm"] {
            assert!(can_run(name), "{name}");
            assert_eq!(picture(name), None);
        }
        for name in ["a.pdf", "b.JPG", "c.zip", "exe", "d.exe.txt", "e.mp4"] {
            assert!(!can_run(name), "{name}");
        }
        assert_eq!(picture("Playa.JPEG"), Some("image/jpeg"));
        assert_eq!(picture("jpg"), None);
    }

    proptest! {
        #[test]
        fn noise_never_crashes(noise in proptest::collection::vec(any::<u8>(), 0..40), name in ".*") {
            if let Some(note) = Note::unpack(&noise) {
                prop_assert_eq!(note.pack(), noise.clone());
            }
            let _ = read_piece(&noise);
            let clean_name = clean(&name);
            prop_assert!(!clean_name.is_empty());
            prop_assert_eq!(clean(&clean_name), clean_name);
        }
    }
}
