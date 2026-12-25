//! Dessine les photos des essais de l'application : deux personnes, une foule, personne, quelqu'un de seul.
//!
//! `cargo run -p tp-ai-worker --example portraits -- <dossier>`
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "../tests/common/paint.rs"]
#[allow(dead_code)]
mod paint;

use std::path::PathBuf;

use image::{ExtendedColorType, save_buffer};
use paint::{Portrait, face, scene};

const SIZE: (u32, u32) = (1600, 1066);

fn main() {
    let folder = PathBuf::from(std::env::args_os().nth(1).expect("dossier attendu"));
    std::fs::create_dir_all(&folder).unwrap();
    let two = [face(480.0, 380.0, 190.0, 0), face(1050.0, 400.0, 180.0, 3)];
    let crowd: Vec<Portrait> = (0..15)
        .map(|i| {
            let (column, row) = (f64::from(i % 5), f64::from(i / 5));
            face(
                200.0 + 300.0 * column,
                180.0 + 300.0 * row,
                110.0,
                i as usize % 4,
            )
        })
        .collect();
    for (name, people) in [
        ("1-deux.png", &two[..]),
        ("2-foule.png", &crowd),
        ("3-vide.png", &[]),
        ("4-seul.png", &[face(720.0, 430.0, 200.0, 1)]),
    ] {
        let pixels = scene(SIZE, people);
        let path = folder.join(name);
        save_buffer(&path, &pixels, SIZE.0, SIZE.1, ExtendedColorType::Rgb8).unwrap();
    }
}
