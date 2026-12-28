//! The order of songs. Pure logic without playback, so that every rule can be tested directly.
//!
//! The list holds what was played, the current entry and what follows. Entries the user added
//! stand directly behind the current one, in the order they were added; the rest of the album or
//! playlist follows them.

use melofy_api::{EntryId, Origin, QueueEntry, Repeat, SongId};

/// Enough to go back through an evening, without growing for ever.
const KEEP_PLAYED: usize = 200;

#[derive(Clone, Copy, Debug)]
struct Entry {
    shown: QueueEntry,
    /// Place in the album or playlist, to undo a shuffle.
    rank: u32,
    /// Could not be played. It stays visible in the past, but nothing goes there by itself.
    broken: bool,
}

/// What was taken out last, and the entry it stood behind.
struct Taken {
    behind: Option<EntryId>,
    entries: Vec<Entry>,
    source: Vec<(SongId, Origin)>,
}

#[derive(Default)]
pub struct Queue {
    entries: Vec<Entry>,
    at: Option<usize>,
    /// The album or playlist, for repeating it.
    source: Vec<(SongId, Origin)>,
    last_id: u64,
    taken: Option<Taken>,
    pub shuffle: bool,
    pub repeat: Repeat,
    random: u64,
}

impl Queue {
    pub fn new(seed: u64) -> Self {
        Self { random: seed | 1, ..Self::default() }
    }

    /// xorshift64*: no dependency needed for the order of songs.
    fn below(&mut self, n: usize) -> usize {
        self.random ^= self.random >> 12;
        self.random ^= self.random << 25;
        self.random ^= self.random >> 27;
        ((self.random.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) as usize) % n.max(1)
    }

    fn entry(&mut self, song: SongId, origin: Origin, rank: u32) -> Entry {
        self.last_id += 1;
        Entry { shown: QueueEntry { id: EntryId(self.last_id), song, origin }, rank, broken: false }
    }

    pub fn current(&self) -> Option<QueueEntry> {
        self.at.map(|i| self.entries[i].shown)
    }

    pub fn upcoming(&self) -> Vec<QueueEntry> {
        let from = self.at.map_or(0, |i| i + 1);
        self.entries[from..].iter().map(|e| e.shown).collect()
    }

    fn position(&self, id: EntryId) -> Option<usize> {
        self.entries.iter().position(|e| e.shown.id == id)
    }

    /// Replaces everything. `start` is an index into `songs`.
    pub fn replace(&mut self, songs: &[SongId], origin: Origin, start: Option<usize>) {
        self.entries.clear();
        self.taken = None;
        self.at = None;
        self.source = songs.iter().map(|&s| (s, origin)).collect();
        if songs.is_empty() {
            return;
        }
        let start = start.filter(|&i| i < songs.len());
        let mut fresh = self.pass();
        match start {
            // Every other song still follows, in random order.
            Some(i) if self.shuffle => {
                if let Some(k) = fresh.iter().position(|e| e.rank == i as u32) {
                    fresh.swap(0, k);
                }
                self.entries = fresh;
                self.at = Some(0);
            }
            // The songs before the chosen one count as played, so "previous" reaches them.
            _ => {
                self.entries = fresh;
                self.at = Some(start.unwrap_or(0));
            }
        }
        self.continue_if_last();
    }

    /// One round through the album or playlist.
    fn pass(&mut self) -> Vec<Entry> {
        let source = std::mem::take(&mut self.source);
        let mut all: Vec<Entry> = source.iter().enumerate().map(|(i, &(s, o))| self.entry(s, o, i as u32)).collect();
        self.source = source;
        if self.shuffle {
            self.mix(&mut all);
        }
        all
    }

    fn mix(&mut self, list: &mut [Entry]) {
        for i in (1..list.len()).rev() {
            list.swap(i, self.below(i + 1));
        }
    }

    /// Repeat: the next round is written behind the last song, so it can follow without a gap.
    fn continue_if_last(&mut self) {
        if self.repeat != Repeat::All || self.at.is_none() {
            return;
        }
        let from = self.at.map_or(0, |i| i + 1);
        if self.entries[from..].iter().any(|e| !e.broken) || self.entries.iter().all(|e| e.broken) {
            return;
        }
        if self.source.is_empty() {
            // Only single songs were played: repeat those.
            self.source = self.entries.iter().filter(|e| !e.broken).map(|e| (e.shown.song, e.shown.origin)).collect();
        }
        let last = self.current().map(|e| e.song);
        let mut round = self.pass();
        if round.len() > 1 && round.first().map(|e| e.shown.song) == last {
            // A shuffled round must not begin with the song that has just ended.
            let k = 1 + self.below(round.len() - 1);
            round.swap(0, k);
        }
        self.entries.extend(round);
    }

    /// More of the album or playlist, which was not complete when it began.
    pub fn extend(&mut self, songs: &[SongId], origin: Origin) {
        let ranks = self.entries.iter().map(|e| e.rank).filter(|&rank| rank != u32::MAX);
        let from = ranks.max().map_or(0, |rank| rank + 1);
        self.source.extend(songs.iter().map(|&song| (song, origin)));
        let new: Vec<Entry> = (from..).zip(songs).map(|(rank, &song)| self.entry(song, origin, rank)).collect();
        if self.shuffle {
            let mut rest = self.entries.split_off(self.after_user_block());
            rest.extend(new);
            self.mix(&mut rest);
            self.entries.extend(rest);
        } else {
            self.entries.extend(new);
        }
    }

    /// What was played shortly before, the current entry and what follows: enough to go on after a
    /// restart. The number is the place of the current one.
    pub fn around(&self, before: usize, after: usize) -> (Vec<QueueEntry>, usize) {
        let Some(at) = self.at else { return (Vec::new(), 0) };
        let from = at.saturating_sub(before);
        let entries = self.entries[from..].iter().take(at - from + 1 + after);
        (entries.map(|e| e.shown).collect(), at - from)
    }

    /// Goes on with a queue of an earlier start.
    pub fn restore(&mut self, songs: &[(SongId, Origin)], at: usize) {
        self.entries.clear();
        self.taken = None;
        self.source = songs.iter().copied().filter(|(_, origin)| *origin != Origin::User).collect();
        let new = songs.iter().enumerate().map(|(rank, &(song, origin))| {
            let rank = if origin == Origin::User { u32::MAX } else { rank as u32 };
            self.last_id += 1;
            Entry { shown: QueueEntry { id: EntryId(self.last_id), song, origin }, rank, broken: false }
        });
        self.entries = new.collect();
        self.at = Some(at).filter(|at| *at < self.entries.len());
    }

    pub fn holds(&self, song: SongId) -> bool {
        self.entries.iter().any(|e| e.shown.song == song)
    }

    /// For a choice that nobody made.
    pub fn any_of(&mut self, songs: &mut Vec<SongId>) -> Option<SongId> {
        (!songs.is_empty()).then(|| {
            let at = self.below(songs.len());
            songs.swap_remove(at)
        })
    }

    fn after_user_block(&self) -> usize {
        let from = self.at.map_or(0, |i| i + 1);
        from + self.entries[from..].iter().take_while(|e| e.shown.origin == Origin::User).count()
    }

    pub fn play_next(&mut self, song: SongId) {
        let e = self.entry(song, Origin::User, u32::MAX);
        self.entries.insert(self.at.map_or(0, |i| i + 1), e);
    }

    pub fn add(&mut self, song: SongId) {
        let e = self.entry(song, Origin::User, u32::MAX);
        self.entries.insert(self.after_user_block(), e);
    }

    /// Many songs at once keep their order.
    pub fn insert_all(&mut self, songs: &[SongId], next: bool) {
        let place = if next { self.at.map_or(0, |i| i + 1) } else { self.after_user_block() };
        let new: Vec<Entry> = songs.iter().map(|&song| self.entry(song, Origin::User, u32::MAX)).collect();
        self.entries.splice(place..place, new);
    }

    /// Only entries that are still to come can be removed.
    pub fn remove(&mut self, id: EntryId) {
        if let Some(i) = self.position(id).filter(|&i| self.at.is_none_or(|at| i > at)) {
            let behind = i.checked_sub(1).map(|before| self.entries[before].shown.id);
            let entry = self.entries.remove(i);
            self.taken = Some(Taken { behind, entries: vec![entry], source: self.source.clone() });
        }
    }

    pub fn clear_upcoming(&mut self) {
        let entries = self.entries.split_off(self.at.map_or(0, |i| i + 1));
        // Otherwise repeat would bring everything back at once.
        let source = std::mem::take(&mut self.source);
        self.taken = Some(Taken { behind: self.entries.last().map(|e| e.shown.id), entries, source });
    }

    /// Puts back what was removed last. The music may have gone on since then: nothing lands
    /// before the current entry.
    pub fn undo(&mut self) {
        let Some(taken) = self.taken.take() else { return };
        let next = self.at.map_or(0, |i| i + 1);
        let place = taken.behind.and_then(|id| self.position(id)).map_or(next, |i| i + 1).max(next);
        self.entries.splice(place..place, taken.entries);
        self.source = taken.source;
    }

    pub fn set_shuffle(&mut self, on: bool) {
        if self.shuffle == on {
            return;
        }
        self.shuffle = on;
        let from = self.after_user_block();
        let mut rest = self.entries.split_off(from);
        if on {
            self.mix(&mut rest);
        } else {
            rest.sort_by_key(|e| e.rank);
        }
        self.entries.extend(rest);
    }

    pub fn set_repeat(&mut self, repeat: Repeat) {
        self.repeat = repeat;
        self.continue_if_last();
    }

    /// The entry that follows by itself when the current song ends.
    pub fn following(&self) -> Option<QueueEntry> {
        if self.repeat == Repeat::One {
            return self.at.map(|i| &self.entries[i]).filter(|e| !e.broken).map(|e| e.shown);
        }
        self.skip_target()
    }

    /// The entry that the user reaches with "next".
    pub fn skip_target(&self) -> Option<QueueEntry> {
        let from = self.at.map_or(0, |i| i + 1);
        self.entries[from..].iter().find(|e| !e.broken).map(|e| e.shown)
    }

    pub fn before(&self) -> Option<QueueEntry> {
        self.entries[..self.at?].iter().rev().find(|e| !e.broken).map(|e| e.shown)
    }

    /// Makes `id` the current entry. What lies between counts as played.
    pub fn go_to(&mut self, id: EntryId) -> bool {
        let Some(i) = self.position(id) else { return false };
        self.at = Some(i);
        let surplus = i.saturating_sub(KEEP_PLAYED);
        self.entries.drain(..surplus);
        self.at = Some(i - surplus);
        self.continue_if_last();
        true
    }

    pub fn mark_broken(&mut self, id: EntryId) {
        if let Some(i) = self.position(id) {
            // Everywhere, and in the next round too. Otherwise a list without audio would go on
            // for ever.
            let song = self.entries[i].shown.song;
            self.entries.iter_mut().filter(|e| e.shown.song == song).for_each(|e| e.broken = true);
            self.source.retain(|s| s.0 != song);
            self.continue_if_last();
        }
    }

    pub fn get(&self, id: EntryId) -> Option<QueueEntry> {
        self.position(id).map(|i| self.entries[i].shown)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use melofy_api::AlbumId;

    const ALBUM: Origin = Origin::Album(AlbumId(1));

    fn songs(n: u32) -> Vec<SongId> {
        (0..n).map(SongId).collect()
    }

    #[test]
    fn a_queue_comes_back_after_a_restart() {
        let mut q = Queue::new(1);
        q.replace(&songs(9), ALBUM, Some(5));
        q.add(SongId(50));
        let (kept, at) = q.around(2, 3);
        assert_eq!((kept.iter().map(|e| e.song.0).collect::<Vec<_>>(), at), (vec![3, 4, 5, 50, 6, 7], 2));
        let mut again = Queue::new(1);
        again.restore(&kept.iter().map(|e| (e.song, e.origin)).collect::<Vec<_>>(), at);
        assert_eq!(again.current().unwrap().song.0, 5);
        again.add(SongId(51));
        assert_eq!(ids(&again), [50, 51, 6, 7]);
        assert_eq!(again.before().unwrap().song.0, 4);
        again.restore(&[], 0);
        assert_eq!(again.current(), None);
    }

    #[test]
    fn a_list_that_arrives_in_parts() {
        let mut q = Queue::new(1);
        q.replace(&songs(3), ALBUM, None);
        q.add(SongId(50));
        let more: Vec<SongId> = (3..6).map(SongId).collect();
        q.extend(&more, ALBUM);
        let next = |q: &Queue| q.upcoming().iter().map(|e| e.song.0).collect::<Vec<_>>();
        assert_eq!(next(&q), [50, 1, 2, 3, 4, 5]);
        q.set_shuffle(true);
        q.extend(&[SongId(6)], ALBUM);
        assert_eq!(next(&q)[0], 50);
        q.set_shuffle(false);
        assert_eq!(next(&q), [50, 1, 2, 3, 4, 5, 6]);
        // Repeating brings all of them back.
        q.set_repeat(Repeat::All);
        let last = q.upcoming().last().unwrap().id;
        q.go_to(last);
        assert_eq!(next(&q), [0, 1, 2, 3, 4, 5, 6]);
    }

    fn ids(q: &Queue) -> Vec<u32> {
        q.upcoming().iter().map(|e| e.song.0).collect()
    }

    fn step(q: &mut Queue) -> Option<u32> {
        let e = q.following()?;
        q.go_to(e.id);
        Some(e.song.0)
    }

    #[test]
    fn album_plays_in_order_and_ends() {
        let mut q = Queue::new(1);
        q.replace(&songs(3), ALBUM, None);
        assert_eq!(q.current().unwrap().song.0, 0);
        assert_eq!((step(&mut q), step(&mut q), step(&mut q)), (Some(1), Some(2), None));
        assert_eq!(q.before().unwrap().song.0, 1);
    }

    #[test]
    fn many_songs_keep_their_order() {
        let mut q = Queue::new(1);
        q.replace(&songs(2), ALBUM, None);
        q.insert_all(&[SongId(7), SongId(8)], false);
        q.insert_all(&[SongId(5), SongId(6)], true);
        q.insert_all(&[SongId(9)], false);
        assert_eq!(ids(&q), [5, 6, 7, 8, 9, 1]);
    }

    #[test]
    fn removing_can_be_undone() {
        let mut q = Queue::new(1);
        q.replace(&songs(5), ALBUM, None);
        let third = q.upcoming()[1].id;
        q.remove(third);
        assert_eq!(ids(&q), [1, 3, 4]);
        q.undo();
        assert_eq!(ids(&q), [1, 2, 3, 4]);
        assert_eq!(q.upcoming()[1].id, third);
        q.undo();
        assert_eq!(ids(&q), [1, 2, 3, 4], "only once");

        q.clear_upcoming();
        q.add(SongId(9));
        q.undo();
        assert_eq!(ids(&q), [1, 2, 3, 4, 9]);
    }

    #[test]
    fn undo_never_lands_in_the_past() {
        let mut q = Queue::new(1);
        q.replace(&songs(5), ALBUM, None);
        q.remove(q.upcoming()[0].id);
        step(&mut q);
        q.undo();
        assert_eq!((q.current().unwrap().song.0, ids(&q)), (2, vec![1, 3, 4]));
        // A new album makes the old removal meaningless.
        q.clear_upcoming();
        q.replace(&songs(2), ALBUM, None);
        q.undo();
        assert_eq!(ids(&q), [1]);
    }

    #[test]
    fn starting_in_the_middle_keeps_the_way_back() {
        let mut q = Queue::new(1);
        q.replace(&songs(5), ALBUM, Some(3));
        assert_eq!(ids(&q), [4]);
        assert_eq!(q.before().unwrap().song.0, 2);
    }

    #[test]
    fn added_songs_come_before_the_album_in_the_order_of_adding() {
        let mut q = Queue::new(1);
        q.replace(&songs(3), ALBUM, None);
        q.add(SongId(10));
        q.add(SongId(11));
        q.play_next(SongId(12));
        assert_eq!(ids(&q), [12, 10, 11, 1, 2]);
        let second = q.upcoming()[1].id;
        q.remove(second);
        assert_eq!(ids(&q), [12, 11, 1, 2]);
        q.remove(q.current().unwrap().id);
        assert_eq!(q.current().unwrap().song.0, 0);
        q.clear_upcoming();
        assert_eq!(q.following(), None);
    }

    #[test]
    fn shuffle_keeps_every_song_exactly_once_and_can_be_undone() {
        for seed in 1..50 {
            let mut q = Queue::new(seed);
            q.replace(&songs(20), ALBUM, None);
            q.add(SongId(99));
            q.set_shuffle(true);
            let mixed = ids(&q);
            assert_eq!(mixed[0], 99, "what the user added stays in front");
            let mut sorted = mixed[1..].to_vec();
            assert_ne!(sorted, (1..20).collect::<Vec<_>>());
            sorted.sort_unstable();
            assert_eq!(sorted, (1..20).collect::<Vec<_>>());
            q.set_shuffle(false);
            assert_eq!(ids(&q)[1..], (1..20).collect::<Vec<_>>());
        }
    }

    #[test]
    fn a_shuffled_album_starts_with_the_chosen_song() {
        let mut q = Queue::new(5);
        q.set_shuffle(true);
        q.replace(&songs(12), ALBUM, Some(7));
        assert_eq!(q.current().unwrap().song.0, 7);
        assert_eq!(q.upcoming().len(), 11);
    }

    #[test]
    fn repeat_all_goes_round_and_repeat_one_stays() {
        let mut q = Queue::new(1);
        q.set_repeat(Repeat::All);
        q.replace(&songs(3), ALBUM, None);
        let heard: Vec<_> = (0..7).filter_map(|_| step(&mut q)).collect();
        assert_eq!(heard, [1, 2, 0, 1, 2, 0, 1]);
        q.set_repeat(Repeat::One);
        assert_eq!((step(&mut q), step(&mut q)), (Some(1), Some(1)));
        assert_eq!(q.skip_target().unwrap().song.0, 2);
    }

    #[test]
    fn a_shuffled_round_does_not_begin_with_the_song_that_ended() {
        for seed in 1..40 {
            let mut q = Queue::new(seed);
            q.set_shuffle(true);
            q.set_repeat(Repeat::All);
            q.replace(&songs(4), ALBUM, None);
            let mut last = q.current().unwrap().song.0;
            for _ in 0..40 {
                let next = step(&mut q).unwrap();
                assert_ne!(next, last);
                last = next;
            }
        }
    }

    #[test]
    fn broken_songs_are_passed_over_and_cannot_loop_for_ever() {
        let mut q = Queue::new(1);
        q.set_repeat(Repeat::All);
        q.replace(&songs(2), ALBUM, None);
        let next = q.following().unwrap().id;
        q.mark_broken(next);
        q.mark_broken(q.current().unwrap().id);
        assert_eq!(q.following(), None);
    }

    #[test]
    fn one_good_song_among_broken_ones_repeats_alone() {
        let mut q = Queue::new(1);
        q.set_repeat(Repeat::All);
        q.replace(&songs(4), ALBUM, None);
        for _ in 0..3 {
            let next = q.following().unwrap();
            assert_ne!(next.song.0, 0);
            q.mark_broken(next.id);
        }
        assert_eq!((step(&mut q), step(&mut q)), (Some(0), Some(0)));
    }

    /// Whatever the order of commands, no song is lost or doubled by shuffling.
    #[test]
    fn random_commands_never_lose_a_song() {
        for seed in 1..200u64 {
            let mut q = Queue::new(seed);
            let mut r = Queue::new(seed * 77);
            q.replace(&songs(15), ALBUM, None);
            let mut expected: Vec<u32> = (0..15).collect();
            let mut heard = vec![0];
            for i in 0..200 {
                match r.below(6) {
                    0 => q.set_shuffle(true),
                    1 => q.set_shuffle(false),
                    2 => {
                        q.add(SongId(100 + i));
                        expected.push(100 + i);
                    }
                    3 => {
                        q.play_next(SongId(500 + i));
                        expected.push(500 + i);
                    }
                    _ => heard.extend(step(&mut q)),
                }
            }
            while let Some(s) = step(&mut q) {
                heard.push(s);
            }
            heard.sort_unstable();
            expected.sort_unstable();
            assert_eq!(heard, expected, "seed {seed}");
        }
    }
}
