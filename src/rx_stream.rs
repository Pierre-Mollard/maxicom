//! The bytes received (MAX-252), whatever the modes fed (MAX-290)
//!
//! The terminal raw panel shows them as a hex dump, the API's `raw` reads them. Each byte has
//! an absolute offset, counted from the first byte received on this screen: dropping old bytes
//! doesn't change the others', so a dump line (offset / width) stays the same line. Up to
//! `rx_bytes`, the oldest bytes dropped past it

use std::{collections::VecDeque, ops::Range};

use jiff::Timestamp;

/// The least bytes kept, whatever `rx_bytes` says
const MIN_CAPACITY: usize = 64 * 1024;

#[derive(Debug)]
pub struct RxStream {
    bytes: VecDeque<u8>,
    /// The offset of `bytes[0]`
    start: u64,
    capacity: usize,
    /// When the reads came in (MAX-300): a read's first offset and its time, in order. A read
    /// in the same millisecond as the one before adds none: its bytes take that one's time
    times: VecDeque<(u64, Timestamp)>,
}

impl RxStream {
    /// A stream keeping `capacity` bytes at most (64 KiB at least)
    pub fn new(capacity: usize) -> Self {
        Self {
            bytes: VecDeque::new(),
            start: 0,
            capacity: capacity.max(MIN_CAPACITY),
            times: VecDeque::new(),
        }
    }

    /// Adds a read come in now, the oldest bytes dropped past the ceiling; returns its first
    /// byte's offset
    pub fn push(&mut self, bytes: &[u8]) -> u64 {
        self.push_at(bytes, Timestamp::now())
    }

    /// Adds a read come in `at`, as `push`
    pub fn push_at(&mut self, bytes: &[u8], at: Timestamp) -> u64 {
        let offset = self.end();
        let same_ms = |(_, last): &(u64, Timestamp)| last.as_millisecond() == at.as_millisecond();
        if !bytes.is_empty() && !self.times.back().is_some_and(same_ms) {
            self.times.push_back((offset, at));
        }
        self.bytes.extend(bytes);
        if let Some(over) = self.bytes.len().checked_sub(self.capacity) {
            self.bytes.drain(..over);
            self.start += over as u64;
            // the read holding the first byte kept stays
            while self
                .times
                .get(1)
                .is_some_and(|&(next, _)| next <= self.start)
            {
                self.times.pop_front();
            }
        }
        offset
    }

    pub fn clear(&mut self) {
        self.start = self.end();
        self.bytes.clear();
        self.times.clear();
    }

    /// When the byte at `offset` came in: its read's time (MAX-300); none when it isn't kept
    pub fn time_of(&self, offset: u64) -> Option<Timestamp> {
        if !(self.start..self.end()).contains(&offset) {
            return None;
        }
        let read = self.times.partition_point(|&(first, _)| first <= offset);
        Some(self.times.get(read.checked_sub(1)?)?.1)
    }

    /// The most bytes kept
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// The first byte kept
    #[inline]
    pub fn start(&self) -> u64 {
        self.start
    }

    /// Past the last byte received
    #[inline]
    pub fn end(&self) -> u64 {
        self.start + self.bytes.len() as u64
    }

    /// The bytes of `range` still kept, joined
    pub fn bytes(&self, range: Range<u64>) -> Vec<u8> {
        let (front, back) = self.slices(range);
        [front, back].concat()
    }

    /// The bytes of `range` still kept, in one or two slices (the store is a ring)
    pub fn slices(&self, range: Range<u64>) -> (&[u8], &[u8]) {
        let local = |offset: u64| (offset.clamp(self.start, self.end()) - self.start) as usize;
        let from = local(range.start);
        let to = local(range.end).max(from);
        let (front, back) = self.bytes.as_slices();
        let split = front.len();
        (
            &front[from.min(split)..to.min(split)],
            &back[from.saturating_sub(split)..to.saturating_sub(split)],
        )
    }
}

#[cfg(test)]
#[path = "tests/rx_stream.rs"]
mod tests;
