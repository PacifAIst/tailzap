// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! Links to YouTube, and where the page gets a small picture of the film.
//!
//! The person who sends a link asks their own tailzap server for the picture, and passes it on with the
//! message. So YouTube never learns the address of either of them, and the other person's device asks
//! nobody at all.

/// How long the name of a film is.
pub const NAME: usize = 11;
/// The largest picture that the server passes on, in bytes.
pub const LARGEST: usize = 512 * 1_024;
/// The largest picture that one page sends to the other.
pub const SMALL: usize = 24 * 1_024;
/// The longest title, in letters.
pub const TITLE: usize = 120;
/// The server tells the title in this line of its answer, with every special letter written as %XX.
pub const TITLE_LINE: &str = "film-title";

/// Finds the first film that a text links to, and returns its name.
#[must_use]
pub fn film(text: &str) -> Option<&str> {
    text.split_whitespace().find_map(from_link)
}

fn from_link(word: &str) -> Option<&str> {
    let word = word
        .strip_prefix("https://")
        .or_else(|| word.strip_prefix("http://"))?;
    let (host, rest) = word.split_once('/')?;
    let host = host.to_ascii_lowercase();
    let host = ["www.", "m.", "music."]
        .iter()
        .find_map(|start| host.strip_prefix(start))
        .unwrap_or(&host);
    let name = match host {
        "youtu.be" => rest,
        "youtube.com" | "youtube-nocookie.com" => {
            if let Some(query) = rest.strip_prefix("watch?") {
                query.split('&').find_map(|part| part.strip_prefix("v="))?
            } else {
                ["shorts/", "live/", "embed/", "v/"]
                    .iter()
                    .find_map(|start| rest.strip_prefix(start))?
            }
        }
        _ => return None,
    };
    let end = name.find(['?', '&', '#', '/']).unwrap_or(name.len());
    is_name(&name[..end]).then_some(&name[..end])
}

/// Whether this can be the name of a film.
#[must_use]
pub fn is_name(name: &str) -> bool {
    name.len() == NAME
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
}

/// Where the own server has the picture of a film.
#[must_use]
pub fn path(film: &str) -> String {
    format!("/film/{film}")
}

/// Which film an address made by [`path`] is about.
#[must_use]
pub fn parse(path: &str) -> Option<&str> {
    path.strip_prefix("/film/").filter(|name| is_name(name))
}

/// What one page tells the other: the name of the film, its title and its picture.
#[must_use]
pub fn pack(film: &str, title: &str, picture: &[u8]) -> Vec<u8> {
    let title: String = title.chars().take(TITLE).collect();
    let long = u16::try_from(title.len()).unwrap_or_default();
    [
        film.as_bytes(),
        &long.to_le_bytes(),
        title.as_bytes(),
        picture,
    ]
    .concat()
}

/// Reads what [`pack`] has written.
#[must_use]
pub fn unpack(bytes: &[u8]) -> Option<(&str, &str, &[u8])> {
    let (film, rest) = bytes.split_at_checked(NAME)?;
    let (long, rest) = rest.split_first_chunk::<2>()?;
    let (title, picture) = rest.split_at_checked(usize::from(u16::from_le_bytes(*long)))?;
    let film = std::str::from_utf8(film)
        .ok()
        .filter(|name| is_name(name))?;
    let title = std::str::from_utf8(title).ok()?;
    let fits = title.chars().count() <= TITLE && !picture.is_empty() && picture.len() <= SMALL;
    fits.then_some((film, title, picture))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_of_link_is_known() {
        for link in [
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            "https://youtube.com/watch?app=desktop&v=dQw4w9WgXcQ&t=42s",
            "https://m.youtube.com/watch?v=dQw4w9WgXcQ#top",
            "http://youtu.be/dQw4w9WgXcQ?si=abcdef",
            "https://youtu.be/dQw4w9WgXcQ",
            "https://www.youtube.com/shorts/dQw4w9WgXcQ?feature=share",
            "https://YouTube.com/live/dQw4w9WgXcQ/",
            "https://music.youtube.com/watch?v=dQw4w9WgXcQ&list=RDAMVM",
            "https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ",
            "Look at this: https://youtu.be/dQw4w9WgXcQ 😂",
        ] {
            assert_eq!(film(link), Some("dQw4w9WgXcQ"), "{link}");
        }
    }

    #[test]
    fn everything_else_is_not_a_film() {
        for text in [
            "",
            "youtu.be/dQw4w9WgXcQ",
            "https://youtu.be/",
            "https://youtu.be/short",
            "https://www.youtube.com/",
            "https://www.youtube.com/@tailzap",
            "https://www.youtube.com/watch?list=dQw4w9WgXcQ",
            "https://www.youtube.com/watch?v=dQw4w9WgXcQQ",
            "https://www.youtube.com/watch?v=dQw4w9Wg/cQ",
            "https://youtube.com.example.com/watch?v=dQw4w9WgXcQ",
            "https://notyoutube.com/watch?v=dQw4w9WgXcQ",
            "https://example.com/?u=https://youtu.be/dQw4w9WgXcQ",
        ] {
            assert_eq!(film(text), None, "{text}");
        }
    }

    #[test]
    fn addresses_have_only_a_name() {
        assert_eq!(parse(&path("dQw4w9WgXcQ")), Some("dQw4w9WgXcQ"));
        for wrong in [
            "/film/",
            "/film/../r/abcde",
            "/film/dQw4w9WgXcQ/",
            "/films/dQw4w9WgXcQ",
        ] {
            assert_eq!(parse(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn a_picture_comes_back_as_it_was() {
        let packed = pack("dQw4w9WgXcQ", "Gatos y más ⚡", b"\xff\xd8picture");
        assert_eq!(
            unpack(&packed),
            Some(("dQw4w9WgXcQ", "Gatos y más ⚡", &b"\xff\xd8picture"[..]))
        );
        for end in 0..packed.len() - 9 {
            assert_eq!(unpack(&packed[..end]), None, "cut after {end}");
        }
        assert_eq!(unpack(&pack("dQw4w9WgXcQ", "", &vec![0; SMALL + 1])), None);
        assert_eq!(unpack(&pack("dQw4w9WgX<Q", "", b"1")), None);
        let long = pack("dQw4w9WgXcQ", &"é".repeat(500), b"1");
        assert_eq!(
            unpack(&long).map(|film| film.1.chars().count()),
            Some(TITLE)
        );
    }
}
