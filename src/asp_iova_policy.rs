pub(super) const IDLE_LIMIT: usize = 4;
pub(super) const HISTORY_CAPACITY: usize = 32;

// The stream implicitly scopes this key to one decoder and its live VE handle.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Key {
    pub(super) dev: u64,
    pub(super) ino: u64,
    pub(super) fbm: usize,
    pub(super) size: u32,
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) pitch: u32,
    pub(super) uv_offset: u32,
    pub(super) phy_offset: u32,
    pub(super) span: u32,
}

#[derive(Clone, Copy, Default)]
struct Entry {
    key: Key,
    last: u64,
    gap: u64,
}

#[derive(Default)]
pub(super) struct History {
    entries: [Entry; HISTORY_CAPACITY],
    len: usize,
    sequence: u64,
}

impl History {
    pub(super) fn len(&self) -> usize {
        self.len
    }

    pub(super) fn clear(&mut self) {
        self.len = 0;
        self.sequence = 0;
    }

    pub(super) fn remember(&mut self, key: Key) -> bool {
        let existing = self.entries[..self.len]
            .iter()
            .position(|entry| entry.key == key);
        let index = if let Some(index) = existing {
            index
        } else if self.len < HISTORY_CAPACITY {
            let index = self.len;
            self.len += 1;
            index
        } else {
            return false;
        };
        // The number of successful binds is bounded by the positive i64 VA
        // submission token. Keep a separate ordinal for skipped submissions.
        self.sequence += 1;
        let entry = &mut self.entries[index];
        *entry = Entry {
            key,
            last: self.sequence,
            gap: if existing.is_some() {
                self.sequence - entry.last
            } else {
                0
            },
        };
        true
    }

    pub(super) fn keep(&self, eligible: impl Iterator<Item = (usize, Key)>) -> Option<u32> {
        // Retain the four lowest scores across the whole qualified set. The
        // largest predicted next use loses first, then latest last use, then
        // the highest slot. A first-use gap tracks the *current* key count.
        let empty = (u64::MAX, u64::MAX, usize::MAX);
        let mut best = [empty; IDLE_LIMIT];
        for (slot, key) in eligible {
            let entry = self.entries[..self.len]
                .iter()
                .find(|entry| entry.key == key)?;
            let gap = if entry.gap == 0 {
                self.len as u64
            } else {
                entry.gap
            };
            let score = (entry.last + gap, entry.last, slot);
            if let Some(at) = best.iter().position(|&other| score < other) {
                best[at..].rotate_right(1);
                best[at] = score;
            }
        }
        Some(
            best.iter()
                .filter(|&&score| score != empty)
                .fold(0, |mask, &(_, _, slot)| mask | (1 << slot)),
        )
    }
}
