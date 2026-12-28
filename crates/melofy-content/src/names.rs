//! What a file name tells when the tags do not.

/// `03 - Ferry in Fog`, `03. Ferry in Fog`, `03 Ferry in Fog` and `1-03 Ferry in Fog` give track
/// number and title. Without a number at the start, everything is the title.
pub fn track_and_title(stem: &str) -> (Option<u32>, String) {
    let whole = || (None, stem.trim().to_owned());
    let digits = |text: &str| text.bytes().take_while(u8::is_ascii_digit).count();
    let mut rest = stem.trim();
    let mut number = digits(rest);
    // A disc number in front of the track number.
    if number == 1 && rest[1..].starts_with('-') && digits(&rest[2..]) == 2 {
        rest = &rest[2..];
        number = 2;
    }
    // Three digits and more are a name, such as "1974, Ladder"; so is a number alone.
    if number == 0 || number > 2 {
        return whole();
    }
    let (track, after) = rest.split_at(number);
    let title = after.trim_start_matches([' ', '.', '-', '_', ')']);
    // "2nd Street" and "99 Lamps" look alike to a rule. A leading zero, a second digit or a sign
    // after the number makes it a track number.
    let sign = after.trim_start().starts_with(['.', '-', '_', ')']);
    let separated = title.len() < after.len();
    if title.is_empty() || !separated || !(sign || track.starts_with('0')) {
        return whole();
    }
    (track.parse().ok().filter(|n| *n > 0), title.trim().to_owned())
}

/// `CD1`, `Disc 2`, `Disk 03`: a part of the album in the folder above.
pub fn is_disc_folder(name: &str) -> bool {
    let name = name.trim().to_lowercase();
    ["cd", "disc", "disk"].iter().any(|word| {
        name.strip_prefix(word).is_some_and(|rest| {
            let rest = rest.trim_start_matches([' ', '-', '_', '.']);
            (1..=2).contains(&rest.len()) && rest.bytes().all(|b| b.is_ascii_digit())
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_only_where_they_are_meant() {
        let read = |stem| {
            let (number, title) = track_and_title(stem);
            (number, title)
        };
        for stem in [
            "03 - Ferry in Fog",
            "03. Ferry in Fog",
            "03 Ferry in Fog",
            "3. Ferry in Fog",
            "1-03 Ferry in Fog",
            "03_Ferry in Fog",
        ] {
            assert_eq!(read(stem), (Some(3), "Ferry in Fog".into()), "{stem}");
        }
        for stem in ["99 Lamps", "2nd Street", "1974, Ladder", "07", "रात की आवाज़", "7", "", "00", "3 -"]
        {
            assert_eq!(read(stem), (None, stem.into()), "{stem}");
        }
    }

    #[test]
    fn discs() {
        assert!(["CD1", "Disc 2", "disk 03", "CD-1"].iter().all(|n| is_disc_folder(n)));
        assert!(!["CD", "Discovery", "CD 2001", "Disc One"].iter().any(|n| is_disc_folder(n)));
    }
}
