//! RQ-142 — asynchronous hover picking in the product render path.
//!
//! A ring of `MAP_READ` staging buffers over the viewport id texture. Each
//! frame the picker copies only a small `TILE x TILE` texel tile centred on
//! the hover point (5 x 5 = 100 bytes of texels in a 1 280-byte staging
//! buffer) rather than the whole id texture (6.4 MB at 1600 x 1000), maps it
//! asynchronously and reads the answer on a later frame once the map callback
//! has fired. Nothing here blocks: the caller pumps the device
//! (`PollType::Poll`) and drains; any stall the caller has to take is counted
//! in `sync_waits` and is what the harness's predicate flags.
//!
//! The development pick bench (`scarpa_viewer_bench`, mode pick) uses this
//! one type. No interactive window is built yet (RQ-037), so nothing else
//! calls it: the product `scarpa view` capture path reads picks synchronously.

use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Instant;

/// Width/height of the copied tile in texels (odd: the pick point is its centre).
pub const TILE: u32 = 5;
/// Row pitch of the staging buffer. wgpu requires a 256-byte row multiple
/// whenever the copy has more than one row; 5 texels x 4 bytes = 20 bytes per
/// row, so every row carries padding the read skips.
pub const TILE_ROW_BYTES: u32 = 256;
/// Default ring depth: the map of frame N is read during frame N+1, so two
/// slots would suffice; four leaves room for a slow frame without stalling.
pub const SLOTS: usize = 4;

#[derive(Clone, Copy)]
struct Pending {
    t_req: Instant,
    frame: u32,
    col: u32,
    row: u32,
}

pub struct HoverPicker {
    bufs: Vec<wgpu::Buffer>,
    pending: Vec<Option<Pending>>,
    tx: Sender<usize>,
    rx: Receiver<usize>,
    /// Last item index read back (0 = nothing under the cursor; the id
    /// texture stores item index + 1).
    pub last_item: u32,
    /// The frame number of the request the last answer belongs to.
    pub last_frame: u32,
    pub resolved: u64,
    pub picks_nonzero: u64,
    pub latencies_ms: Vec<f64>,
    pub wait_frames: Vec<u32>,
    /// Synchronous readback waits: blocking waits taken to obtain a pick
    /// answer in the same frame as its copy (the bench's control path; the
    /// product window and scripted hosts keep this at 0 — the answer always
    /// arrives through the map callback channel on a later frame).
    pub sync_waits: u64,
    /// Pacing fence waits: bounded `poll(Wait)` calls the host issues at the
    /// frame start for the previous submission to complete (the headless
    /// analogue of vsync; the scripted host waits once per frame after the
    /// first, the window host only while a pick copy is in flight). A fence
    /// wait is not a readback wait: it never reads the map — the callback
    /// delivers the answer.
    pub fence_waits: u64,
}

impl HoverPicker {
    pub fn new(device: &wgpu::Device, slots: usize) -> HoverPicker {
        let slots = slots.max(2);
        let size = (TILE_ROW_BYTES as u64) * (TILE as u64);
        let mut bufs = Vec::with_capacity(slots);
        for i in 0..slots {
            bufs.push(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(&format!("hover-tile-{i}")),
                size,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            }));
        }
        let (tx, rx) = channel::<usize>();
        HoverPicker {
            bufs,
            pending: vec![None; slots],
            tx,
            rx,
            last_item: 0,
            last_frame: 0,
            resolved: 0,
            picks_nonzero: 0,
            latencies_ms: Vec::new(),
            wait_frames: Vec::new(),
            sync_waits: 0,
            fence_waits: 0,
        }
    }

    pub fn slots(&self) -> usize {
        self.bufs.len()
    }

    /// Bytes copied per frame: the tile's staging buffer, not the id texture.
    pub fn bytes_per_pick(&self) -> u64 {
        (TILE_ROW_BYTES as u64) * (TILE as u64)
    }

    pub fn in_flight(&self, slot: usize) -> bool {
        self.pending[slot].is_some()
    }

    /// Queue the copy of the tile centred on the pick point `(px, py)`
    /// (viewport-local device px, top-left origin, clamped to the id texture).
    /// Returns the texel offset of the pick point inside the tile.
    pub fn copy_at(&self, encoder: &mut wgpu::CommandEncoder, id_tex: &wgpu::Texture, id_w: u32, id_h: u32, px: u32, py: u32, slot: usize) -> (u32, u32) {
        let w = TILE.min(id_w.max(1));
        let h = TILE.min(id_h.max(1));
        let px = px.min(id_w.saturating_sub(1));
        let py = py.min(id_h.saturating_sub(1));
        let x0 = px.saturating_sub(w / 2).min(id_w.saturating_sub(w));
        let y0 = py.saturating_sub(h / 2).min(id_h.saturating_sub(h));
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture: id_tex, mip_level: 0, origin: wgpu::Origin3d { x: x0, y: y0, z: 0 }, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo { buffer: &self.bufs[slot], layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(TILE_ROW_BYTES), rows_per_image: Some(h) } },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        (px - x0, py - y0)
    }

    /// Register the asynchronous map for the copy just submitted for `slot`.
    /// Never waits: the callback sends the slot index when the map completes.
    pub fn map(&mut self, slot: usize, frame: u32, col: u32, row: u32) {
        self.pending[slot] = Some(Pending { t_req: Instant::now(), frame, col, row });
        let tx = self.tx.clone();
        let slice = self.bufs[slot].slice(..);
        slice.map_async(wgpu::MapMode::Read, move |r| {
            if r.is_ok() {
                let _ = tx.send(slot);
            }
        });
    }

    /// Read every slot whose map callback has fired: take the picked texel,
    /// unmap, update counters. Never waits. Answers whose request frame is at
    /// or after `now_frame` (or inside warm-up) are read and dropped from the
    /// latency statistics (`warmup` frames are not recorded).
    pub fn drain(&mut self, now_frame: u32, warmup: u32) {
        while let Ok(done) = self.rx.try_recv() {
            let Some(p) = self.pending[done].take() else { continue };
            let value = {
                let slice = self.bufs[done].slice(..);
                match slice.get_mapped_range() {
                    Ok(data) => {
                        let off = p.row as usize * TILE_ROW_BYTES as usize + p.col as usize * 4;
                        if off + 4 <= data.len() {
                            u32::from_le_bytes([data[off], data[off + 1], data[off + 2], data[off + 3]])
                        } else {
                            0
                        }
                    }
                    Err(_) => 0,
                }
            };
            self.bufs[done].unmap();
            let latency = (Instant::now() - p.t_req).as_secs_f64() * 1000.0;
            self.last_item = value;
            self.last_frame = p.frame;
            if p.frame >= warmup {
                self.resolved += 1;
                if value != 0 {
                    self.picks_nonzero += 1;
                }
                self.latencies_ms.push(latency);
                self.wait_frames.push(now_frame.saturating_sub(p.frame));
            }
        }
    }

}
