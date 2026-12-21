//! Spectrum view data for the Spectral Compressor's GUI.
//!
//! The audio thread publishes a [`SpectrumSnapshot`] into a [`SpectrumView`]
//! holder at display rate (~30 Hz); the editor reads the latest snapshot
//! each frame.
//!
//! # Real-time safety
//!
//! Publication uses a lock-free, allocation-free triple buffer:
//!
//! * Three snapshot slots are pre-allocated once (each sized for the largest
//!   supported window: `MAX_WINDOW_SIZE / 2 + 1` bins).
//! * A single atomic word holds three 2-bit slot indices (`front`, `middle`,
//!   `back`) plus a freshness bit. The writer (audio thread) exclusively owns
//!   `back`, writes in place with no heap traffic, then swaps `back`/`middle`
//!   with one atomic compare-exchange. The reader (GUI thread) atomically
//!   swaps `front`/`middle` when fresh data is available and copies the
//!   snapshot into a GUI-owned [`SpectrumSnapshot`].
//! * Neither side blocks or waits on the other; the audio thread never
//!   allocates, touches an `Arc`, or acquires a lock.

use std::cell::UnsafeCell;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use super::MAX_WINDOW_SIZE;

/// Number of bins pre-allocated per snapshot slot: the largest supported
/// window (`MAX_WINDOW_SIZE`) has `MAX_WINDOW_SIZE / 2 + 1` realfft bins.
pub const MAX_SNAPSHOT_BINS: usize = MAX_WINDOW_SIZE / 2 + 1;

/// Number of slots in the triple buffer (front / middle / back).
const SLOT_COUNT: usize = 3;

/// One frame of analyzer data for the spectrum display.
#[derive(Debug, Clone, Default)]
pub struct SpectrumSnapshot {
    /// Input spectrum (envelope follower magnitudes) in dBFS, one entry per
    /// FFT bin (window_size / 2 + 1).
    pub magnitudes_db: Vec<f32>,
    /// The downwards threshold curve in dB, same bin layout — drawn as the
    /// overlay the user tunes against.
    pub thresholds_db: Vec<f32>,
    /// Sample rate at publish time (for the frequency axis).
    pub sample_rate: f32,
    /// FFT window size at publish time.
    pub window_size: usize,
}

impl SpectrumSnapshot {
    /// The bin index a frequency maps to, or None when out of range.
    pub fn bin_for_frequency(&self, freq: f32) -> Option<usize> {
        if self.window_size == 0 || self.sample_rate <= 0.0 {
            return None;
        }
        let bin_width = self.sample_rate / self.window_size as f32;
        let idx = (freq / bin_width).round() as i64;
        if idx < 0 {
            Some(0)
        } else if (idx as usize) < self.magnitudes_db.len() {
            Some(idx as usize)
        } else {
            None
        }
    }

    /// A snapshot with both bin vectors pre-allocated to the maximum window
    /// size and logical length zero (nothing published yet).
    fn preallocated() -> Self {
        Self {
            magnitudes_db: Vec::with_capacity(MAX_SNAPSHOT_BINS),
            thresholds_db: Vec::with_capacity(MAX_SNAPSHOT_BINS),
            sample_rate: 0.0,
            window_size: 0,
        }
    }
}

// Packed state layout (single atomic):
//   bits 0..2  : front  — reader-owned slot
//   bits 2..4  : middle — most recently published slot (not owned by either)
//   bits 4..6  : back   — writer-owned slot
//   bit  6     : fresh  — middle holds data the reader has not taken yet
const FRONT_SHIFT: usize = 0;
const MIDDLE_SHIFT: usize = 2;
const BACK_SHIFT: usize = 4;
const FRESH_BIT: usize = 1 << 6;
const SLOT_MASK: usize = 0b11;

const INITIAL_STATE: usize = 2 | (1 << MIDDLE_SHIFT) | (0 << BACK_SHIFT);

struct SpectrumViewInner {
    /// Packed (front, middle, back, fresh) slot state. See the shift
    /// constants above.
    state: AtomicUsize,
    /// Triple-buffered snapshot storage. Slot ownership is transferred only
    /// through `state`; the writer exclusively touches `back`, the reader
    /// exclusively touches `front`, and `middle` is never borrowed.
    slots: UnsafeCell<[SpectrumSnapshot; SLOT_COUNT]>,
}

// SAFETY: access to each slot is serialized by the atomic slot protocol in
// `state`: at any instant the writer only mutates the `back` slot, the reader
// only reads the `front` slot, and the `middle` slot is never borrowed.
unsafe impl Sync for SpectrumViewInner {}

impl SpectrumViewInner {
    fn new() -> Self {
        Self {
            state: AtomicUsize::new(INITIAL_STATE),
            slots: UnsafeCell::new(std::array::from_fn(|_| SpectrumSnapshot::preallocated())),
        }
    }
}

/// Shared handle to the latest spectrum snapshot.
///
/// Cloning the handle is cheap (`Arc`). The audio thread calls
/// [`SpectrumView::publish_with`]; the GUI thread calls
/// [`SpectrumView::latest`].
#[derive(Clone)]
pub struct SpectrumView(Arc<SpectrumViewInner>);

impl Default for SpectrumView {
    fn default() -> Self {
        Self::new()
    }
}

impl SpectrumView {
    pub fn new() -> Self {
        Self(Arc::new(SpectrumViewInner::new()))
    }

    /// Publish a snapshot (audio thread).
    ///
    /// `fill` writes directly into the writer-owned pre-allocated slot; the
    /// closure must only mutate the provided snapshot (clear/push within its
    /// pre-allocated capacity, set the scalar fields). No heap allocation
    /// occurs here, and the publish itself is a single atomic
    /// compare-exchange with no blocking.
    pub fn publish_with(&self, fill: impl FnOnce(&mut SpectrumSnapshot)) {
        let state = self.0.state.load(Ordering::Relaxed);
        let back = (state >> BACK_SHIFT) & SLOT_MASK;

        // SAFETY: `back` is the writer-owned slot. The raw pointer avoids
        // creating a reference to the whole slot array (which could alias the
        // reader's slot); only this element is touched by the writer.
        let slot = unsafe { &mut *(self.0.slots.get() as *mut SpectrumSnapshot).add(back) };
        fill(slot);

        // Publish: swap back and middle, mark middle as fresh. The previous
        // middle becomes the new back (writer-owned once this CAS lands).
        let mut state = self.0.state.load(Ordering::Acquire);
        loop {
            let front = (state >> FRONT_SHIFT) & SLOT_MASK;
            let middle = (state >> MIDDLE_SHIFT) & SLOT_MASK;
            let back = (state >> BACK_SHIFT) & SLOT_MASK;
            let new_state = front | (back << MIDDLE_SHIFT) | (middle << BACK_SHIFT) | FRESH_BIT;
            match self.0.state.compare_exchange_weak(
                state,
                new_state,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => break,
                Err(current) => state = current,
            }
        }
    }

    /// Copy the latest snapshot into a GUI-owned [`SpectrumSnapshot`]
    /// (GUI thread). Never blocks on the audio thread: at most a lock-free
    /// compare-exchange, then a plain copy of the reader-owned slot. The
    /// allocation for the returned vectors belongs to the caller's thread.
    pub fn latest(&self) -> SpectrumSnapshot {
        let mut state = self.0.state.load(Ordering::Acquire);
        loop {
            let fresh = state & FRESH_BIT != 0;
            let front = (state >> FRONT_SHIFT) & SLOT_MASK;
            let middle = (state >> MIDDLE_SHIFT) & SLOT_MASK;
            let back = (state >> BACK_SHIFT) & SLOT_MASK;

            let read_slot = if fresh {
                // Claim the fresh middle slot: swap front and middle and
                // clear the freshness bit.
                let new_state =
                    middle | (front << MIDDLE_SHIFT) | (back << BACK_SHIFT);
                match self.0.state.compare_exchange_weak(
                    state,
                    new_state,
                    Ordering::AcqRel,
                    Ordering::Acquire,
                ) {
                    Ok(_) => middle,
                    Err(current) => {
                        state = current;
                        continue;
                    }
                }
            } else {
                // Nothing new published since the last read: the front slot
                // still holds the newest snapshot this reader has seen.
                front
            };

            // SAFETY: `read_slot` is now reader-owned (front), so the writer
            // cannot touch it until this reader swaps again. Raw pointer index
            // so no reference to the other slots is formed.
            let slot = unsafe { &*(self.0.slots.get() as *const SpectrumSnapshot).add(read_slot) };
            return SpectrumSnapshot {
                magnitudes_db: slot.magnitudes_db.clone(),
                thresholds_db: slot.thresholds_db.clone(),
                sample_rate: slot.sample_rate,
                window_size: slot.window_size,
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fill_snapshot(snapshot: &mut SpectrumSnapshot, value: f32, bins: usize) {
        snapshot.sample_rate = 48000.0;
        snapshot.window_size = bins * 2 - 2;
        snapshot.magnitudes_db.clear();
        snapshot.thresholds_db.clear();
        for i in 0..bins {
            snapshot.magnitudes_db.push(value + i as f32);
            snapshot.thresholds_db.push(-value - i as f32);
        }
    }

    #[test]
    fn latest_is_empty_before_first_publish() {
        let view = SpectrumView::new();
        let snapshot = view.latest();
        assert!(snapshot.magnitudes_db.is_empty());
        assert!(snapshot.thresholds_db.is_empty());
        assert_eq!(snapshot.window_size, 0);
    }

    #[test]
    fn publish_then_latest_roundtrips_fields() {
        let view = SpectrumView::new();
        view.publish_with(|s| fill_snapshot(s, 1.0, 17));
        let snapshot = view.latest();
        assert_eq!(snapshot.sample_rate, 48000.0);
        assert_eq!(snapshot.window_size, 32);
        assert_eq!(snapshot.magnitudes_db.len(), 17);
        assert_eq!(snapshot.magnitudes_db[0], 1.0);
        assert_eq!(snapshot.thresholds_db[16], -17.0);
        // Repeated reads without a new publish return the same snapshot.
        let again = view.latest();
        assert_eq!(again.magnitudes_db, snapshot.magnitudes_db);
        assert_eq!(again.thresholds_db, snapshot.thresholds_db);
    }

    #[test]
    fn multiple_publishes_replace_content() {
        let view = SpectrumView::new();
        for round in 0..8 {
            view.publish_with(|s| fill_snapshot(s, round as f32, 8));
            let snapshot = view.latest();
            assert_eq!(snapshot.magnitudes_db.len(), 8);
            assert_eq!(snapshot.magnitudes_db[0], round as f32);
        }
    }

    #[test]
    fn slots_are_preallocated_to_max_window() {
        let view = SpectrumView::new();
        view.publish_with(|s| {
            assert!(
                s.magnitudes_db.capacity() >= MAX_SNAPSHOT_BINS,
                "slot must be pre-allocated for the max window"
            );
            assert!(s.thresholds_db.capacity() >= MAX_SNAPSHOT_BINS);
            fill_snapshot(s, 0.5, 65);
        });
        let snapshot = view.latest();
        assert_eq!(snapshot.magnitudes_db.len(), 65);
    }
}
