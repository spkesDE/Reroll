//! Measurement tool for what one look at the augment screen costs: when no offer is up, which is
//! nearly every tick of a game (D-095: four-card offers must not double it), and when one is and its
//! titles are read.
//!
//! The frame is deterministic noise rather than a screenshot: no button or card matches it, so every
//! reroll box is a miss and the hide-augments button is checked too, which is the idle path, and
//! correlation costs the same whatever the pixels are. An offer is a real screenshot. Only `scan_cards` is timed, so the same file
//! measures any revision of the crate.
//!
//! `cargo test --release -p mayhem-vision --test scan_cost_measure -- --ignored --nocapture`

use std::time::Instant;

use image::{Rgba, RgbaImage};
use mayhem_core::geometry::PixelRect;
use mayhem_core::layout::AugmentLayout;
use mayhem_vision::capture::StillCapture;
use mayhem_vision::ocr::OcrEngine;
use mayhem_vision::offer::{scan_cards, title_line_crops, CardDetectors};
use mayhem_vision::paddle::PaddleRecognizer;

fn noise(width: u32, height: u32) -> RgbaImage {
    let mut state = 0x2545_f491_u32;
    RgbaImage::from_fn(width, height, |_, _| {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        let [a, b, c, _] = state.to_le_bytes();
        Rgba([a, b, c, 255])
    })
}

#[test]
#[ignore = "measurement tool; run with --release --ignored --nocapture"]
fn idle_scan_cost() {
    let detectors = CardDetectors::bundled(Default::default(), Default::default(), Default::default()).unwrap();
    let layout = AugmentLayout::default();
    for (width, height) in [(1920, 1080), (2560, 1440), (3440, 1440)] {
        let mut capture = StillCapture { frame: noise(width, height) };
        let client = PixelRect::new(0, 0, width, height);
        let look = || {
            let scan = scan_cards(&mut capture, &client, &layout, &detectors, false).unwrap();
            assert!(!scan.augment_screen_open(), "noise must not look like an offer");
        };
        report(&format!("{width}x{height}"), 200, look);
    }
}

#[test]
#[ignore = "measurement tool; run with --release --ignored --nocapture"]
fn offer_read_cost() {
    let detectors = CardDetectors::bundled(Default::default(), Default::default(), Default::default()).unwrap();
    let layout = AugmentLayout::default();
    let ocr = PaddleRecognizer::bundled().unwrap();
    let bytes = include_bytes!("fixtures/screens/augments_1920x1200_wrapped_fr.png");
    let frame = image::load_from_memory(bytes).unwrap().to_rgba8();
    let client = PixelRect::new(0, 0, frame.width(), frame.height());
    let mut capture = StillCapture { frame };
    report("offer, scan and OCR", 40, || {
        let titles = scan_cards(&mut capture, &client, &layout, &detectors, true).unwrap().titles.expect("an offer");
        for block in &titles {
            let lines = ocr.recognize_all(&title_line_crops(block, layout.title_lines())).unwrap();
            assert!(lines.iter().any(|line| !line.joined().is_empty()));
        }
    });
}

/// Times `look`, after a warm-up.
fn report(what: &str, runs: usize, mut look: impl FnMut()) {
    for _ in 0..runs / 10 {
        look();
    }
    let mut millis: Vec<f64> = (0..runs)
        .map(|_| {
            let started = Instant::now();
            look();
            started.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    millis.sort_by(f64::total_cmp);
    let mean = millis.iter().sum::<f64>() / millis.len() as f64;
    println!(
        "{what}: median {:.2} ms, mean {mean:.2} ms, p90 {:.2} ms",
        millis[millis.len() / 2],
        millis[millis.len() * 9 / 10]
    );
}
