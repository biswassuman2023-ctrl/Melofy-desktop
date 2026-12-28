//! Lyrics written for this demo, as LRC text.

use std::sync::{Arc, OnceLock};

use melofy_api::{Lyrics, SongId};

use crate::lyrics::parse;

const FILES: [(SongId, &[u8]); 5] = [
    (SongId(0), include_bytes!("../lyrics/paper-lanterns.txt")),
    (SongId(8), include_bytes!("../lyrics/breakwater.lrc")),
    (SongId(9), include_bytes!("../lyrics/low-tide-radio.lrc")),
    (SongId(11), include_bytes!("../lyrics/signal-loss.lrc")),
    (SongId(12), include_bytes!("../lyrics/lamplight-on-wet-sand.lrc")),
];

pub fn lyrics(song: SongId) -> Option<Arc<Lyrics>> {
    static READ: [OnceLock<Option<Arc<Lyrics>>>; FILES.len()] = [const { OnceLock::new() }; FILES.len()];
    let index = FILES.iter().position(|(id, _)| *id == song)?;
    READ[index].get_or_init(|| parse(FILES[index].1).map(Arc::new)).clone()
}
