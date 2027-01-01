//! Bounded in-memory frame ring buffer: latest N frames, capped total payload bytes.

use std::collections::VecDeque;
use std::sync::Arc;

use crate::protocol::FrameFormat;

/// A frame accepted by ingest and stored in the ring.
#[derive(Debug, Clone)]
pub struct StoredFrame {
    /// Server-assigned monotonic ingest sequence (1-based; names snapshot files).
    pub ingest_seq: u64,
    pub device_id: String,
    /// Sequence number from the frame header.
    pub seq: u32,
    pub timestamp_us: u64,
    /// Wall-clock receive time (Unix epoch milliseconds).
    pub received_at_ms: u64,
    pub width: u16,
    pub height: u16,
    pub format: FrameFormat,
    /// Snapshot file path, if `--out` saved this frame.
    pub saved_path: Option<String>,
    pub payload: Arc<[u8]>,
}

impl StoredFrame {
    pub fn payload_len(&self) -> usize {
        self.payload.len()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PushOutcome {
    /// True when the frame was stored; false when it alone exceeds the byte cap.
    pub stored: bool,
    /// How many older frames were evicted to make room.
    pub evicted: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RingStats {
    pub count: usize,
    pub capacity: usize,
    pub bytes: usize,
    pub max_bytes: usize,
    pub pushed: u64,
    pub evicted: u64,
    pub refused: u64,
}

/// Bounded ring of accepted frames. Eviction is oldest-first; the newest frame is
/// always kept unless it alone exceeds `max_bytes`.
#[derive(Debug, Clone)]
pub struct FrameRing {
    capacity: usize,
    max_bytes: usize,
    frames: VecDeque<StoredFrame>,
    bytes: usize,
    pushed: u64,
    evicted: u64,
    refused: u64,
}

impl FrameRing {
    pub fn new(capacity: usize, max_bytes: usize) -> Self {
        Self {
            capacity,
            max_bytes,
            frames: VecDeque::new(),
            bytes: 0,
            pushed: 0,
            evicted: 0,
            refused: 0,
        }
    }

    pub fn push(&mut self, frame: StoredFrame) -> PushOutcome {
        let len = frame.payload.len();
        if self.capacity == 0 || len > self.max_bytes {
            self.refused += 1;
            return PushOutcome {
                stored: false,
                evicted: 0,
            };
        }
        let mut evicted_now = 0u64;
        while self.frames.len() >= self.capacity || self.bytes + len > self.max_bytes {
            match self.frames.pop_front() {
                Some(old) => {
                    self.bytes -= old.payload.len();
                    self.evicted += 1;
                    evicted_now += 1;
                }
                None => break,
            }
        }
        self.bytes += len;
        self.frames.push_back(frame);
        self.pushed += 1;
        PushOutcome {
            stored: true,
            evicted: evicted_now,
        }
    }

    pub fn latest(&self) -> Option<&StoredFrame> {
        self.frames.back()
    }

    pub fn latest_for_device(&self, device_id: &str) -> Option<&StoredFrame> {
        self.frames
            .iter()
            .rev()
            .find(|f| f.device_id == device_id)
    }

    pub fn latest_with_format(&self, format: FrameFormat) -> Option<&StoredFrame> {
        self.frames.iter().rev().find(|f| f.format == format)
    }

    pub fn iter(&self) -> impl Iterator<Item = &StoredFrame> {
        self.frames.iter()
    }

    pub fn len(&self) -> usize {
        self.frames.len()
    }

    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    pub fn stats(&self) -> RingStats {
        RingStats {
            count: self.frames.len(),
            capacity: self.capacity,
            bytes: self.bytes,
            max_bytes: self.max_bytes,
            pushed: self.pushed,
            evicted: self.evicted,
            refused: self.refused,
        }
    }
}
