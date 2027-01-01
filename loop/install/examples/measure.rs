//! Developer measurement helper (not part of the shipped stub):
//!
//! ```text
//! cargo run --release --example measure -- <stub> <payload-dir> <target> <version> <out-setup>
//! ```
//!
//! Builds the deterministic archive, measures compress/decompress throughput
//! for none/deflate/zstd, writes the setup executable with the default
//! compression via the same library append helper xtask uses, and reports
//! read-back validation timing.

use std::path::PathBuf;
use std::time::Instant;

use scarpa_install::compress::{compress, decompress_bounded, Compression};
use scarpa_install::{
    append_setup, build_payload_archive, read_setup_payload, DEFAULT_COMPRESSION,
};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() != 5 {
        eprintln!(
            "usage: measure <stub> <payload-dir> <target> <version> <out-setup>\n\
             (stub: release scarpa-install binary; payload-dir: flat staged payload directory)"
        );
        std::process::exit(2);
    }
    let stub = PathBuf::from(&args[0]);
    let payload = PathBuf::from(&args[1]);
    let target = &args[2];
    let version = &args[3];
    let out = PathBuf::from(&args[4]);
    if let Err(e) = run(&stub, &payload, target, version, &out) {
        eprintln!("measure failed: {e}");
        std::process::exit(1);
    }
}

fn run(
    stub: &std::path::Path,
    payload: &std::path::Path,
    target: &str,
    version: &str,
    out: &std::path::Path,
) -> scarpa_install::InstallResult<()> {
    let archive = build_payload_archive(payload, target, version)?;
    let archive_mb = archive.len() as f64 / (1024.0 * 1024.0);
    println!(
        "archive: {} bytes ({:.2} MiB uncompressed)",
        archive.len(),
        archive_mb
    );

    for compression in [Compression::None, Compression::Deflate, Compression::Zstd] {
        let t0 = Instant::now();
        let compressed = compress(&archive, compression)?;
        let compress_ms = t0.elapsed().as_secs_f64() * 1000.0;
        // Warm + correctness.
        let decoded = decompress_bounded(&compressed, archive.len() as u64, compression)?;
        assert_eq!(decoded.len(), archive.len());
        drop(decoded);
        let mut best_mbps = 0.0f64;
        let mut best_ms = f64::MAX;
        for _ in 0..7 {
            let t = Instant::now();
            let decoded = decompress_bounded(&compressed, archive.len() as u64, compression)?;
            let secs = t.elapsed().as_secs_f64();
            assert_eq!(decoded.len(), archive.len());
            let mbps = archive_mb / secs.max(1e-9);
            if mbps > best_mbps {
                best_mbps = mbps;
                best_ms = secs * 1000.0;
            }
        }
        println!(
            "{:<7} compressed {:>10} bytes ({:.1}%)  compress {:>8.1} ms  decompress best {:>7.1} ms = {:>7.1} MB/s (uncompressed)",
            compression.name(),
            compressed.len(),
            100.0 * compressed.len() as f64 / archive.len() as f64,
            compress_ms,
            best_ms,
            best_mbps
        );
    }

    println!(
        "default compression: {}",
        DEFAULT_COMPRESSION.name()
    );
    let report = append_setup(stub, payload, target, version, DEFAULT_COMPRESSION, out)?;
    let json = serde_json::to_string_pretty(&report)
        .map_err(|e| scarpa_install::InstallError::io_reason(out, e.to_string()))?;
    println!("append report: {json}");

    // Read-back timing through the installer's own validator.
    let _ = read_setup_payload(out)?;
    let mut best_total_ms = f64::MAX;
    let mut read_verify_ms = 0;
    let mut decompress_ms = 0;
    for _ in 0..5 {
        let t = Instant::now();
        let setup = read_setup_payload(out)?;
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        read_verify_ms = setup.read_verify_ms;
        decompress_ms = setup.decompress_ms;
        if ms < best_total_ms {
            best_total_ms = ms;
        }
    }
    println!(
        "read_setup_payload best: {:.1} ms total (read+sha {} ms, decompress+sha {} ms)",
        best_total_ms, read_verify_ms, decompress_ms
    );
    Ok(())
}
