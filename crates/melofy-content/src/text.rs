//! Many short strings in one block of memory, with a second, folded copy for searching.

use std::sync::Arc;

/// Longer filters are cut. Nobody types more, and it bounds the work.
const MAX_FILTER_CHARS: usize = 200;
const MAX_FILTER_WORDS: usize = 8;

#[derive(Default)]
pub struct Texts {
    shown: String,
    shown_ends: Vec<u32>,
    /// Every entry is followed by a line feed, so that no match can span two entries.
    folded: String,
    folded_ends: Vec<u32>,
}

impl Texts {
    pub fn with_capacity(entries: usize, bytes: usize) -> Self {
        Self {
            shown: String::with_capacity(bytes),
            shown_ends: Vec::with_capacity(entries),
            folded: String::with_capacity(bytes + entries),
            folded_ends: Vec::with_capacity(entries),
        }
    }

    pub fn push(&mut self, text: &str) {
        self.push_with(|out| out.push_str(text));
    }

    /// Lets `write` append the next entry in place, which saves a temporary string.
    pub fn push_with(&mut self, write: impl FnOnce(&mut String)) {
        let start = self.shown.len();
        write(&mut self.shown);
        self.shown_ends.push(self.shown.len() as u32);
        fold_into(&self.shown[start..], &mut self.folded);
        self.folded.push('\n');
        self.folded_ends.push(self.folded.len() as u32);
    }

    /// Takes back the last entry.
    pub fn pop(&mut self) {
        self.shown_ends.pop();
        self.folded_ends.pop();
        self.shown.truncate(self.shown_ends.last().map_or(0, |e| *e as usize));
        self.folded.truncate(self.folded_ends.last().map_or(0, |e| *e as usize));
    }

    pub fn shrink(&mut self) {
        self.shown.shrink_to_fit();
        self.shown_ends.shrink_to_fit();
        self.folded.shrink_to_fit();
        self.folded_ends.shrink_to_fit();
    }

    pub fn len(&self) -> usize {
        self.shown_ends.len()
    }

    pub fn get(&self, index: usize) -> Arc<str> {
        Arc::from(slice(&self.shown, &self.shown_ends, index))
    }

    /// The form used for comparing: lower case, without accents.
    pub fn folded(&self, index: usize) -> &str {
        slice(&self.folded, &self.folded_ends, index).trim_end_matches('\n')
    }

    /// Calls `found` once for every entry that contains `word`, in ascending order.
    pub fn find(&self, word: &str, mut found: impl FnMut(usize)) {
        let (mut index, mut from) = (0, 0);
        while let Some(hit) = self.folded[from..].find(word) {
            let at = from + hit;
            while self.folded_ends[index] as usize <= at {
                index += 1;
            }
            found(index);
            from = self.folded_ends[index] as usize;
        }
    }
}

fn slice<'a>(block: &'a str, ends: &[u32], index: usize) -> &'a str {
    let start = if index == 0 { 0 } else { ends[index - 1] as usize };
    &block[start..ends[index] as usize]
}

/// Splits what the user typed into folded words. All of them must be found.
pub fn search_words(filter: &str) -> Vec<String> {
    let short: String = filter.chars().take(MAX_FILTER_CHARS).collect();
    let mut folded = String::with_capacity(short.len());
    fold_into(&short, &mut folded);
    let mut words: Vec<String> = folded.split_whitespace().take(MAX_FILTER_WORDS).map(String::from).collect();
    words.sort();
    words.dedup();
    words
}

/// Keeps what is marked in both lists.
pub fn both(keep: &mut [bool], hits: &[bool]) {
    keep.iter_mut().zip(hits).for_each(|(k, h)| *k &= h);
}

fn fold_into(text: &str, out: &mut String) {
    if text.is_ascii() {
        let start = out.len();
        out.push_str(text);
        out[start..].make_ascii_lowercase();
        return;
    }
    for c in text.chars().flat_map(char::to_lowercase) {
        match plain_letter(c) {
            Some(plain) => out.push(plain),
            None => out.push(c),
        }
    }
}

/// So that "mare" finds "Maré". Only Latin letters: in other scripts the marks carry meaning.
fn plain_letter(c: char) -> Option<char> {
    Some(match c {
        'à'..='å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'č' => 'c',
        'è'..='ë' | 'ē' | 'ė' | 'ę' | 'ě' => 'e',
        'ì'..='ï' | 'ī' | 'į' | 'ı' => 'i',
        'ł' => 'l',
        'ñ' | 'ń' | 'ň' => 'n',
        'ò'..='ö' | 'ø' | 'ō' | 'ő' => 'o',
        'ř' => 'r',
        'ś' | 'š' | 'ş' => 's',
        'ù'..='ü' | 'ū' | 'ů' | 'ű' => 'u',
        'ý' | 'ÿ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        '’' | '‘' => '\'',
        _ => return None,
    })
}

/// The form used for comparing: lower case, without accents.
pub fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    fold_into(text, &mut out);
    out
}

/// Longer than any real title, and short enough for ten thousand rows.
const MAX_CHARS: usize = 500;

/// Text from a file or server, made harmless for one line: no control characters, no direction
/// overrides that would make other text on the screen look different, limited length.
pub fn clean(text: &str) -> Option<String> {
    let hidden = |c: char| {
        c.is_control() || matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{FEFF}')
    };
    let line: String = text.trim().chars().filter(|c| !hidden(*c)).take(MAX_CHARS).collect();
    let line = line.trim();
    (!line.is_empty()).then(|| line.to_owned())
}

/// UTF-8 or marked UTF-16. Older files are often in a Western code page, for which Latin-1 is
/// close enough to be readable.
pub fn decode(bytes: &[u8]) -> String {
    let utf16 = |unit: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = bytes[2..].chunks_exact(2).map(|b| unit([b[0], b[1]])).collect();
        String::from_utf16_lossy(&units)
    };
    match bytes {
        [0xFF, 0xFE, ..] => utf16(u16::from_le_bytes),
        [0xFE, 0xFF, ..] => utf16(u16::from_be_bytes),
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => match std::str::from_utf8(bytes) {
            Ok(text) => text.into(),
            Err(_) => bytes.iter().map(|b| char::from(*b)).collect(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_each_entry_once_and_never_across_entries() {
        let mut texts = Texts::default();
        ["Low Tide Radio", "radio RADIO", "", "Maré", "रात की आवाज़"].iter().for_each(|t| texts.push(t));
        let find = |word: &str| {
            let mut hits = vec![];
            texts.find(word, |i| hits.push(i));
            hits
        };
        assert_eq!(find("radio"), [0, 1]);
        assert_eq!(find("mare"), [3]);
        assert_eq!(find("आवाज़"), [4]);
        assert_eq!(find("oradio"), [0usize; 0]);
        assert_eq!(&*texts.get(3), "Maré");
        texts.pop();
        assert_eq!((texts.len(), texts.folded(3)), (4, "mare"));
    }

    #[test]
    fn filter_is_split_folded_and_bounded() {
        assert_eq!(search_words("  RADIO  Maré radio "), ["mare", "radio"]);
        assert!(search_words(" \n ").is_empty());
        assert!(search_words(&"a b c d e f g h i j k ".repeat(1000)).len() <= MAX_FILTER_WORDS);
    }
}
