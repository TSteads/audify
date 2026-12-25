//! The play queue: pure data, no audio, no database.

use std::collections::HashSet;

use rand::seq::SliceRandom;
use serde::{Deserialize, Serialize};

pub type Uid = u64;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    /// Unique per queue entry, as a song can be queued more than once.
    pub uid: Uid,
    pub track_id: i64,
    /// Added by hand, rather than as part of an album or playlist.
    pub manual: bool,
    /// Place in the unshuffled order.
    order: f64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Queue {
    items: Vec<Item>,
    index: usize,
    pub shuffle: bool,
    pub repeat: Repeat,
    next_uid: Uid,
}

impl Queue {
    pub fn items(&self) -> &[Item] {
        &self.items
    }
    pub fn index(&self) -> usize {
        self.index
    }
    pub fn current(&self) -> Option<&Item> {
        self.items.get(self.index)
    }
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    fn item(&mut self, track_id: i64, manual: bool, order: f64) -> Item {
        self.next_uid += 1;
        Item { uid: self.next_uid, track_id, manual, order }
    }

    /// Replaces the queue. With shuffle on and no explicit start, a random
    /// song goes first.
    pub fn replace(&mut self, tracks: &[i64], start: Option<usize>) {
        self.items = tracks
            .iter()
            .enumerate()
            .map(|(i, id)| self.item(*id, false, i as f64))
            .collect::<Vec<_>>();
        self.index = start.unwrap_or(0).min(self.items.len().saturating_sub(1));
        if self.shuffle && !self.items.is_empty() {
            if start.is_none() {
                self.index = rand::random_range(0..self.items.len());
            }
            self.shuffle_items();
        }
    }

    fn shuffle_items(&mut self) {
        let current = self.items.remove(self.index);
        self.items.shuffle(&mut rand::rng());
        self.items.insert(0, current);
        self.index = 0;
    }

    pub fn set_shuffle(&mut self, shuffle: bool) {
        if self.shuffle == shuffle {
            return;
        }
        self.shuffle = shuffle;
        let Some(uid) = self.current().map(|i| i.uid) else { return };
        if shuffle {
            // Songs queued by hand stay up next.
            let queued = self.manual_run();
            let manual: Vec<Item> = self.items.drain(self.index + 1..queued).collect();
            self.shuffle_items();
            self.items.splice(1..1, manual);
        } else {
            self.items.sort_by(|a, b| a.order.total_cmp(&b.order));
            self.index = self.position(uid).unwrap_or(0);
        }
    }

    /// Another song takes the place of one, wherever it is queued.
    pub fn substitute(&mut self, old: i64, new: i64) {
        for item in self.items.iter_mut().filter(|i| i.track_id == old) {
            item.track_id = new;
        }
    }

    pub fn position(&self, uid: Uid) -> Option<usize> {
        self.items.iter().position(|i| i.uid == uid)
    }

    pub fn jump(&mut self, uid: Uid) -> bool {
        match self.position(uid) {
            Some(index) => {
                self.index = index;
                true
            }
            None => false,
        }
    }

    /// End of the run of hand-queued songs right after the current one.
    fn manual_run(&self) -> usize {
        let start = (self.index + 1).min(self.items.len());
        start + self.items[start..].iter().take_while(|i| i.manual).count()
    }

    /// Queues songs. `first` puts them right after the current song; otherwise
    /// they go behind songs queued earlier, but before the rest of the album
    /// or playlist.
    pub fn add(&mut self, tracks: &[i64], first: bool) {
        if self.items.is_empty() {
            self.replace(tracks, Some(0));
            return;
        }
        let at = if first { self.index + 1 } else { self.manual_run() };
        self.insert(at, tracks);
    }

    fn insert(&mut self, at: usize, tracks: &[i64]) {
        // Fractional order values slot the songs in for the unshuffled order too.
        let before = self.items[at - 1].order;
        let after = self
            .items
            .iter()
            .map(|i| i.order)
            .filter(|o| *o > before)
            .fold(f64::INFINITY, f64::min);
        let step = if after.is_finite() {
            (after - before) / (tracks.len() + 1) as f64
        } else {
            1.0
        };
        let new: Vec<Item> = tracks
            .iter()
            .enumerate()
            .map(|(i, id)| self.item(*id, true, before + step * (i + 1) as f64))
            .collect();
        self.items.splice(at..at, new);
    }

    /// Removes entries. Returns true if the current song was among them.
    pub fn remove(&mut self, keep: impl Fn(&Item) -> bool) -> bool {
        let Some(current) = self.current().map(|i| i.uid) else { return false };
        let before = self.items[..self.index].iter().filter(|i| keep(i)).count();
        self.items.retain(|i| keep(i));
        match self.position(current) {
            Some(index) => {
                self.index = index;
                false
            }
            None => {
                // The song after the removed one takes its place.
                self.index = if before < self.items.len() { before } else { 0 };
                true
            }
        }
    }

    /// Moves an entry in front of another, or to the end.
    pub fn move_item(&mut self, uid: Uid, before: Option<Uid>) {
        let current = self.current().map(|i| i.uid);
        let Some(from) = self.position(uid) else { return };
        if before == Some(uid) {
            return;
        }
        let item = self.items.remove(from);
        let to = before.and_then(|b| self.position(b)).unwrap_or(self.items.len());
        self.items.insert(to, item);
        if !self.shuffle {
            // Without shuffle, what you see is the natural order.
            for (i, item) in self.items.iter_mut().enumerate() {
                item.order = i as f64;
            }
        }
        if let Some(index) = current.and_then(|c| self.position(c)) {
            self.index = index;
        }
    }

    /// Drops everything after the current song.
    pub fn clear_upcoming(&mut self) {
        self.items.truncate(self.index + 1);
    }

    /// What plays next. `automatic` means the song ended by itself, which is
    /// when repeating one song applies. Entries in `skip` cannot be played.
    pub fn next(&self, automatic: bool, skip: &HashSet<Uid>) -> Option<&Item> {
        let usable = |item: &&Item| !skip.contains(&item.uid);
        if automatic && self.repeat == Repeat::One {
            return self.current().filter(usable);
        }
        let later = self.items.get(self.index + 1..)?.iter().find(usable);
        if later.is_some() || self.repeat == Repeat::Off {
            return later;
        }
        self.items[..=self.index].iter().find(usable)
    }

    pub fn previous(&self, skip: &HashSet<Uid>) -> Option<&Item> {
        let usable = |item: &&Item| !skip.contains(&item.uid);
        let earlier = self.items.get(..self.index)?.iter().rev().find(usable);
        if earlier.is_some() || self.repeat == Repeat::Off {
            return earlier;
        }
        self.items[self.index..].iter().rev().find(usable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn queue(count: i64) -> Queue {
        let mut queue = Queue::default();
        queue.replace(&(1..=count).collect::<Vec<_>>(), Some(0));
        queue
    }
    fn ids(queue: &Queue) -> Vec<i64> {
        queue.items().iter().map(|i| i.track_id).collect()
    }
    fn none() -> HashSet<Uid> {
        HashSet::new()
    }

    #[test]
    fn queued_songs_come_before_the_rest() {
        let mut q = queue(3);
        q.add(&[10], false);
        q.add(&[11], false);
        q.add(&[12], true);
        assert_eq!(ids(&q), [1, 12, 10, 11, 2, 3]);
    }

    #[test]
    fn shuffle_keeps_current_and_restores_order() {
        let mut q = queue(50);
        let uid = q.items()[20].uid;
        q.jump(uid);
        q.add(&[99], true);
        q.set_shuffle(true);
        assert_eq!(q.current().unwrap().uid, uid);
        assert_eq!(q.items()[1].track_id, 99);
        assert_eq!(q.items().len(), 51);
        q.set_shuffle(false);
        assert_eq!(q.index(), 20);
        let mut expected: Vec<i64> = (1..=50).collect();
        expected.insert(21, 99);
        assert_eq!(ids(&q), expected);
    }

    #[test]
    fn repeat_modes() {
        let mut q = queue(2);
        let last = q.items()[1].uid;
        q.jump(last);
        assert!(q.next(true, &none()).is_none());
        q.repeat = Repeat::All;
        assert_eq!(q.next(true, &none()).unwrap().track_id, 1);
        q.repeat = Repeat::One;
        assert_eq!(q.next(true, &none()).unwrap().track_id, 2);
        assert_eq!(q.next(false, &none()).unwrap().track_id, 1);
        assert!(q.next(true, &q.items().iter().map(|i| i.uid).collect()).is_none());
    }

    #[test]
    fn removing_and_moving_track_the_current_song() {
        let mut q = queue(5);
        let uid = q.items()[2].uid;
        q.jump(uid);
        assert!(!q.remove(|i| i.track_id != 1));
        assert_eq!(q.current().unwrap().track_id, 3);
        assert!(q.remove(|i| i.track_id != 3));
        assert_eq!(q.current().unwrap().track_id, 4);
        let last = q.items().last().unwrap().uid;
        let first = q.items()[0].uid;
        q.move_item(last, Some(first));
        assert_eq!(ids(&q), [5, 2, 4]);
        assert_eq!(q.current().unwrap().track_id, 4);
        assert!(q.remove(|_| false));
        assert!(q.current().is_none() && q.next(true, &none()).is_none());
    }
}
