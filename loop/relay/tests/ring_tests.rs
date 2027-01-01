//! Ring buffer, registry, fps cap and device-stat unit tests.

use std::sync::Arc;
use std::time::{Duration, Instant};

use scarpa_relay::error::RelayError;
use scarpa_relay::protocol::{AudioCodec, FrameFormat};
use scarpa_relay::registry::*;
use scarpa_relay::ring::*;

fn frame(ingest_seq: u64, device: &str, seq: u32, format: FrameFormat, len: usize) -> StoredFrame {
    StoredFrame {
        ingest_seq,
        device_id: device.to_string(),
        seq,
        timestamp_us: 1000 + seq as u64,
        received_at_ms: 1_700_000_000_000 + ingest_seq,
        width: 640,
        height: 480,
        format,
        saved_path: None,
        payload: Arc::from(vec![seq as u8; len]),
    }
}

#[test]
fn ring_keeps_latest_n_and_counts_evictions() {
    let mut ring = FrameRing::new(3, 1024 * 1024);
    assert!(ring.is_empty());
    assert!(ring.latest().is_none());
    for i in 1..=5 {
        let out = ring.push(frame(i, "dev-1", i as u32, FrameFormat::Jpeg, 10));
        assert!(out.stored);
        assert_eq!(out.evicted, if i > 3 { 1 } else { 0 });
    }
    assert_eq!(ring.len(), 3);
    assert_eq!(ring.iter().map(|f| f.ingest_seq).collect::<Vec<_>>(), vec![3, 4, 5]);
    assert_eq!(ring.latest().unwrap().ingest_seq, 5);
    let stats = ring.stats();
    assert_eq!(stats.count, 3);
    assert_eq!(stats.capacity, 3);
    assert_eq!(stats.bytes, 30);
    assert_eq!(stats.pushed, 5);
    assert_eq!(stats.evicted, 2);
    assert_eq!(stats.refused, 0);
}

#[test]
fn ring_byte_cap_evicts_oldest_and_refuses_single_oversize_frame() {
    let mut ring = FrameRing::new(8, 100);
    assert!(ring.push(frame(1, "d", 1, FrameFormat::Jpeg, 60)).stored);
    let out = ring.push(frame(2, "d", 2, FrameFormat::Jpeg, 60));
    assert!(out.stored);
    assert_eq!(out.evicted, 1);
    assert_eq!(ring.len(), 1);
    assert_eq!(ring.stats().bytes, 60);
    assert_eq!(ring.latest().unwrap().ingest_seq, 2);

    // A frame larger than the whole byte budget is refused and does not evict.
    let out = ring.push(frame(3, "d", 3, FrameFormat::Png, 101));
    assert!(!out.stored);
    assert_eq!(out.evicted, 0);
    assert_eq!(ring.len(), 1);
    assert_eq!(ring.latest().unwrap().ingest_seq, 2);
    assert_eq!(ring.stats().refused, 1);

    // Exactly the budget fits.
    let out = ring.push(frame(4, "d", 4, FrameFormat::Png, 100));
    assert!(out.stored);
    assert_eq!(out.evicted, 1);
    assert_eq!(ring.len(), 1);
    assert_eq!(ring.stats().bytes, 100);

    // Zero capacity refuses everything.
    let mut empty = FrameRing::new(0, 100);
    assert!(!empty.push(frame(1, "d", 1, FrameFormat::Jpeg, 1)).stored);
    assert_eq!(empty.stats().refused, 1);
}

#[test]
fn ring_latest_for_device_and_latest_with_format() {
    let mut ring = FrameRing::new(8, 1024 * 1024);
    ring.push(frame(1, "dev-1", 1, FrameFormat::Jpeg, 5));
    ring.push(frame(2, "dev-2", 1, FrameFormat::Png, 5));
    ring.push(frame(3, "dev-1", 2, FrameFormat::Jpeg, 5));

    assert_eq!(ring.latest_for_device("dev-1").unwrap().ingest_seq, 3);
    assert_eq!(ring.latest_for_device("dev-2").unwrap().ingest_seq, 2);
    assert!(ring.latest_for_device("dev-9").is_none());
    assert_eq!(ring.latest().unwrap().ingest_seq, 3);
    // Latest JPEG is #3 even though the overall latest is PNG? Here latest overall is #3 (JPEG).
    ring.push(frame(4, "dev-2", 2, FrameFormat::Png, 5));
    assert_eq!(ring.latest().unwrap().ingest_seq, 4);
    assert_eq!(ring.latest_with_format(FrameFormat::Jpeg).unwrap().ingest_seq, 3);
    assert_eq!(ring.latest_with_format(FrameFormat::Png).unwrap().ingest_seq, 4);
    assert!(ring.latest_with_format(FrameFormat::Rgb).is_none());
    assert_eq!(ring.latest_for_device("dev-2").unwrap().ingest_seq, 4);
}

#[test]
fn registry_enforces_max_devices_and_keeps_disconnected_history() {
    let now = Instant::now();
    let mut reg = DeviceRegistry::new(2);
    let id1 = reg.register("phone-a", Role::Camera, "192.168.1.10:5000", 1000, now).unwrap();
    assert_eq!(id1, "dev-1");
    let id2 = reg.register("phone-b", Role::Mic, "192.168.1.11:5000", 1000, now).unwrap();
    assert_eq!(id2, "dev-2");
    let err = reg.register("phone-c", Role::View, "192.168.1.12:5000", 1000, now).unwrap_err();
    assert_eq!(err, RelayError::MaxDevices { max: 2 });
    assert_eq!(reg.connected_count(), 2);

    // Disconnect the first; history stays, connected count drops, a new device fits.
    let rec = reg.disconnect("dev-1", 2000).unwrap();
    assert!(!rec.connected);
    assert_eq!(rec.disconnected_at_ms, Some(2000));
    assert_eq!(reg.connected_count(), 1);
    let id3 = reg.register("phone-c", Role::View, "192.168.1.12:5000", 3000, now).unwrap();
    assert_eq!(id3, "dev-3");
    assert_eq!(reg.connected_count(), 2);
    assert_eq!(reg.devices().len(), 3);
    assert!(reg.contains("dev-1"));
    assert!(!reg.contains("dev-99"));
    assert!(reg.get("dev-99").is_none());
    // Disconnecting an unknown device is None; disconnecting twice keeps the first time.
    assert!(reg.disconnect("dev-99", 4000).is_none());
    reg.disconnect("dev-1", 5000);
    assert_eq!(reg.get("dev-1").unwrap().disconnected_at_ms, Some(2000));
}

#[test]
fn registry_frame_admission_and_stats() {
    let now = Instant::now();
    let mut reg = DeviceRegistry::new(4);
    let id = reg.register("phone", Role::Camera, "10.0.0.2:1234", 1000, now).unwrap();
    let min_interval = Duration::from_millis(200); // 5 fps cap

    // First frame allowed immediately.
    assert!(reg.frame_allowed_by_fps(&id, now, min_interval));
    reg.record_frame_accepted(&id, 640, 480, FrameFormat::Jpeg, 1234, 1100, now);

    // Second frame 50 ms later is over the cap; 199 ms later still over; 200 ms is allowed.
    assert!(!reg.frame_allowed_by_fps(&id, now + Duration::from_millis(50), min_interval));
    reg.record_frame_dropped(&id);
    reg.record_frame_rejected(&id);
    assert!(!reg.frame_allowed_by_fps(&id, now + Duration::from_millis(199), min_interval));
    assert!(reg.frame_allowed_by_fps(&id, now + Duration::from_millis(200), min_interval));

    let rec = reg.get(&id).unwrap();
    assert_eq!(rec.frames_accepted, 1);
    assert_eq!(rec.frames_received, 0);
    assert_eq!(rec.dropped_frames, 1);
    assert_eq!(rec.frames_rejected, 1);
    assert_eq!(rec.bytes_received, 1234);
    assert_eq!(rec.width, Some(640));
    assert_eq!(rec.height, Some(480));
    assert_eq!(rec.format, Some(FrameFormat::Jpeg));
    assert_eq!(rec.last_frame_ms, Some(1100));

    let status = rec.status_at(now + Duration::from_millis(200), 1300);
    assert_eq!(status.resolution.as_deref(), Some("640x480"));
    assert_eq!(status.format.as_deref(), Some("jpeg"));
    assert_eq!(status.last_frame_age_ms, Some(200));
    assert_eq!(status.role, "camera");
    assert!(status.connected);
    assert!(status.streaming);
    assert_eq!(status.dropped_frames, 1);
    assert_eq!(status.connected_for_ms, 300);

    // Serialized field names stay stable for /api/status consumers.
    let v = serde_json::to_value(&status).unwrap();
    for key in [
        "id", "name", "role", "connected", "streaming", "fps", "width", "height",
        "resolution", "format", "last_frame_ms", "frames_received", "frames_accepted",
        "dropped_frames", "frames_rejected", "bytes_received", "audio_chunks", "audio_bytes",
    ] {
        assert!(v.get(key).is_some(), "missing status field {key}");
    }
}

#[test]
fn registry_audio_stats_and_streaming_window() {
    let now = Instant::now();
    let mut reg = DeviceRegistry::new(4);
    let mic = reg.register("mic", Role::Mic, "10.0.0.3:1", 100, now).unwrap();
    let view = reg.register("view", Role::View, "10.0.0.4:1", 100, now).unwrap();

    assert!(!reg.get(&mic).unwrap().streaming_at(now));
    reg.record_audio_accepted(&mic, AudioCodec::WebmOpus, 512, 200, now);
    reg.record_audio_accepted(&mic, AudioCodec::Pcm16Mono16k, 320, 450, now + Duration::from_millis(250));
    reg.record_audio_rejected(&mic);
    let rec = reg.get(&mic).unwrap();
    assert_eq!(rec.audio_chunks, 2);
    assert_eq!(rec.audio_bytes, 832);
    assert_eq!(rec.audio_rejected, 1);
    assert_eq!(rec.last_audio_codec, Some(AudioCodec::Pcm16Mono16k));
    assert_eq!(rec.last_audio_ms, Some(450));
    assert!(rec.streaming_at(now + Duration::from_millis(250)));
    // Streaming window is 5 s after the last accepted audio chunk.
    assert!(rec.streaming_at(now + Duration::from_millis(250) + STREAMING_WINDOW));
    assert!(!rec.streaming_at(now + Duration::from_millis(250) + STREAMING_WINDOW + Duration::from_millis(1)));

    // A view device never counts as streaming media.
    let vrec = reg.get(&view).unwrap();
    assert!(!vrec.streaming_at(now));
    assert!(!vrec.role.allows_frames());
    assert!(!vrec.role.allows_audio());
    // Camera allows both frames and audio; mic allows audio only.
    assert!(Role::Camera.allows_frames() && Role::Camera.allows_audio());
    assert!(!Role::Mic.allows_frames() && Role::Mic.allows_audio());
    assert!(!Role::View.allows_frames() && !Role::View.allows_audio());

    // Disconnected devices are not streaming.
    reg.disconnect(&mic, 500);
    assert!(!reg.get(&mic).unwrap().streaming_at(now + Duration::from_millis(250)));
}

#[test]
fn registry_measures_fps_over_a_two_second_window() {
    let base = Instant::now();
    let mut reg = DeviceRegistry::new(2);
    let id = reg.register("cam", Role::Camera, "10.0.0.5:1", 0, base).unwrap();
    // One sample: not enough to measure a rate.
    reg.record_frame_accepted(&id, 320, 240, FrameFormat::Jpeg, 10, 1, base);
    assert_eq!(reg.get(&id).unwrap().fps_at(base), 0.0);
    // Five more samples every 200 ms (5 fps over 1.0 s span between first and sixth).
    for i in 1..=5u64 {
        let t = base + Duration::from_millis(i * 200);
        reg.record_frame_accepted(&id, 320, 240, FrameFormat::Jpeg, 10, i, t);
    }
    let fps = reg.get(&id).unwrap().fps_at(base + Duration::from_millis(1000));
    assert!((fps - 5.0).abs() <= 0.11, "fps = {fps}");
    // Three seconds later all samples are outside the 2 s window.
    let stale = reg.get(&id).unwrap().fps_at(base + Duration::from_millis(5000));
    assert_eq!(stale, 0.0);
    // Old samples are pruned so the buffer stays bounded across long streams.
    let late = base + Duration::from_secs(10);
    reg.record_frame_accepted(&id, 320, 240, FrameFormat::Jpeg, 10, 99, late);
    assert!(reg.get(&id).unwrap().fps_samples.len() <= 2);
}

#[test]
fn device_names_and_roles_are_strictly_validated() {
    assert_eq!(sanitize_device_name("  Pixel 9 - rear  ").unwrap(), "Pixel 9 - rear");
    assert_eq!(sanitize_device_name("phone_1.2").unwrap(), "phone_1.2");
    assert_eq!(sanitize_device_name(&"a".repeat(48)).unwrap().len(), 48);
    for bad in [
        "",
        "   ",
        &"a".repeat(49),
        "bad/name",
        "bad\\name",
        "bad:name",
        "bad\nname",
        "bad\u{0000}name",
        "café",
        "emoji📱",
        "bad\"quote",
    ] {
        let err = sanitize_device_name(bad).unwrap_err();
        assert_eq!(err.code(), "invalid_device_name", "{bad:?}");
        assert_eq!(err.http_status(), 400);
    }
    assert_eq!(Role::parse("camera").unwrap(), Role::Camera);
    assert_eq!(Role::parse("mic").unwrap(), Role::Mic);
    assert_eq!(Role::parse("view").unwrap(), Role::View);
    for bad in ["", "Camera", "microphone", "camera2", "mic ", "screen"] {
        let err = Role::parse(bad).unwrap_err();
        assert_eq!(err.code(), "invalid_role", "{bad:?}");
        assert_eq!(err.http_status(), 400);
    }
    assert_eq!(Role::Camera.as_str(), "camera");
    assert_eq!(Role::Mic.as_str(), "mic");
    assert_eq!(Role::View.as_str(), "view");
}
