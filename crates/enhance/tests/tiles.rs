//! Le découpage en tuiles ne se voit pas, quel qu'il soit.

#![allow(clippy::unwrap_used)]

use tp_enhance::tiles::{Cut, Network, Stop, count, enlarge};
use tp_image_core::Error;
use tp_image_core::color::{decode, encode};
use tp_image_core::raster::{Info, Memory, Rows, Space};
use tp_image_core::resample::Plan;

/// Ce que le vrai modèle regarde autour d'un point.
const LOOK: usize = 18;

/// Faux modèle : il recopie chaque pixel et y ajoute un détail tiré de voisins éloignés de
/// `LOOK` pixels au plus. Hors de la tuile, il lit zéro, comme un vrai.
struct Fake {
    scale: usize,
    calls: u32,
    fail_at: Option<u32>,
    broken: fn(&mut Vec<f32>),
}

impl Fake {
    fn new(scale: usize) -> Self {
        Self {
            scale,
            calls: 0,
            fail_at: None,
            broken: |_| {},
        }
    }
}

impl Network for Fake {
    fn scale(&self) -> u32 {
        self.scale as u32
    }

    fn run(&mut self, input: Vec<f32>, w: usize, h: usize) -> Option<Vec<f32>> {
        assert_eq!(input.len(), 3 * w * h);
        assert!(input.iter().all(|v| (0.0..=1.0).contains(v)));
        if self.fail_at == Some(self.calls) {
            return None;
        }
        self.calls += 1;
        let s = self.scale;
        let mut out = vec![0.0; 3 * w * h * s * s];
        let at = |c: usize, x: i64, y: i64| {
            let inside = (0..w as i64).contains(&x) && (0..h as i64).contains(&y);
            if inside {
                input[(c * h + y as usize) * w + x as usize]
            } else {
                0.0
            }
        };
        let far = LOOK as i64;
        for c in 0..3 {
            for y in 0..h * s {
                for x in 0..w * s {
                    let (i, j) = ((x / s) as i64, (y / s) as i64);
                    let around = [(far, 0), (-far, 0), (0, far), (0, -far), (far, -far)];
                    let around = around.map(|(a, b)| at(c, i + a, j + b));
                    let mean = around.iter().sum::<f32>() / 5.0;
                    let sub = ((x % s) + 2 * (y % s)) as f32 * 0.01;
                    out[(c * h * s + y) * w * s + x] = at(c, i, j) * (1.0 - sub) + mean * sub;
                }
            }
        }
        (self.broken)(&mut out);
        Some(out)
    }
}

fn photo(w: u32, h: u32, channels: u32, top: f32) -> Memory {
    let mut samples = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let wave = ((x as f32 * 0.7).sin() * (y as f32 * 0.4).cos() + 1.0) * 0.5;
            let edge = f32::from(u8::from((x / 23 + y / 17) % 2 == 0));
            samples.extend([wave * top, edge * 0.8, wave * edge]);
            if channels == 4 {
                samples.push(wave);
            }
        }
    }
    let info = Info::new(w, h, channels, Space::LinearSrgb).unwrap();
    Memory { info, samples }
}

fn cut(width: u32, height: u32) -> Cut {
    Cut {
        width,
        height,
        margin: 20,
    }
}

fn run(source: &mut Memory, scale: usize, cut: Cut, size: (u32, u32)) -> Vec<f32> {
    let mut out = Vec::new();
    let done = enlarge(
        source,
        &mut Fake::new(scale),
        cut,
        size,
        &mut |_, _| true,
        &mut |r| {
            out.extend_from_slice(r);
            Ok(())
        },
    );
    done.unwrap();
    assert_eq!(out.len(), (size.0 * size.1 * 3) as usize);
    out
}

fn worst(a: &[f32], b: &[f32]) -> f32 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0, f32::max)
}

#[test]
fn every_way_of_cutting_gives_the_same_image() {
    let mut source = photo(150, 110, 3, 1.0);
    let sizes = [
        (2, (300, 220)),
        (2, (261, 191)),
        (4, (600, 440)),
        (4, (450, 330)),
        (4, (900, 660)),
    ];
    for (scale, size) in sizes {
        // Une seule tuile qui contient tout, puis des découpages de plus en plus fins.
        let whole = run(&mut source, scale, cut(256, 256), size);
        for c in [cut(128, 96), cut(72, 72), cut(41, 200), cut(200, 41)] {
            let cuts = run(&mut source, scale, c, size);
            assert_eq!(worst(&whole, &cuts), 0.0, "×{scale} {size:?} {c:?}");
        }
    }
}

#[test]
fn a_margin_shorter_than_the_look_would_show() {
    let mut source = photo(150, 110, 3, 1.0);
    let whole = run(&mut source, 2, cut(256, 256), (300, 220));
    let thin = Cut {
        width: 72,
        height: 72,
        margin: 8,
    };
    assert!(worst(&whole, &run(&mut source, 2, thin, (300, 220))) > 1e-3);
}

#[test]
fn a_photo_smaller_than_the_margin_is_enlarged_too() {
    for (w, h) in [(1, 1), (3, 2), (17, 1), (60, 5)] {
        let mut source = photo(w, h, 3, 1.0);
        let out = run(&mut source, 4, cut(72, 72), (w * 4, h * 4));
        assert!(out.iter().all(|v| v.is_finite()), "{w} {h}");
    }
}

#[test]
fn light_beyond_white_and_below_black_is_kept() {
    let mut bright = photo(90, 70, 3, 6.0);
    bright.samples[3 * 90 * 35 + 1] = -0.4;
    let out = run(&mut bright, 2, cut(72, 72), (180, 140));
    let most = out.iter().copied().fold(0.0, f32::max);
    assert!((5.5..6.5).contains(&most), "{most}");
    assert!(out.iter().any(|v| *v < -0.1));
    // La même photo dans l'intervalle ne reçoit rien de plus.
    let mut plain = photo(90, 70, 3, 1.0);
    let out = run(&mut plain, 2, cut(72, 72), (180, 140));
    assert!(out.iter().all(|v| (0.0..=1.0).contains(v)));
}

#[test]
fn transparency_is_left_to_the_classic_way() {
    let mut four = photo(90, 70, 4, 1.0);
    let mut three = photo(90, 70, 3, 1.0);
    let a = run(&mut four, 2, cut(72, 72), (180, 140));
    assert_eq!(a, run(&mut three, 2, cut(72, 72), (180, 140)));
}

#[test]
fn the_colours_go_through_the_model_unharmed() {
    // Un modèle qui recopie, puis une réduction : la photo revient, à l'arrondi près.
    let mut source = photo(64, 48, 3, 1.0);
    let mut copy = Fake::new(1);
    let mut out = Vec::new();
    enlarge(
        &mut source,
        &mut copy,
        cut(72, 72),
        (64, 48),
        &mut |_, _| true,
        &mut |r| {
            out.extend_from_slice(r);
            Ok(())
        },
    )
    .unwrap();
    assert!(worst(&out, &source.samples) < 2e-6);
    assert!((decode(encode(0.3)) - 0.3).abs() < 1e-6);
}

#[test]
fn progress_is_exact_and_stopping_stops() {
    let mut source = photo(150, 110, 3, 1.0);
    let c = cut(72, 72);
    let total = count(source.info(), c);
    assert_eq!(total, 5 * 4);
    let mut seen = Vec::new();
    let mut fake = Fake::new(2);
    let mut tick = |done, of| {
        seen.push((done, of));
        true
    };
    enlarge(
        &mut source,
        &mut fake,
        c,
        (300, 220),
        &mut tick,
        &mut |_| Ok(()),
    )
    .unwrap();
    assert_eq!(seen, (0..=total).map(|d| (d, total)).collect::<Vec<_>>());

    let mut fake = Fake::new(2);
    let done = enlarge(
        &mut source,
        &mut fake,
        c,
        (300, 220),
        &mut |d, _| d < 3,
        &mut |_| Ok(()),
    );
    assert!(matches!(done, Err(Stop::Work(Error::Cancelled))));
    assert_eq!(fake.calls, 3);
}

#[test]
fn a_model_that_fails_or_lies_is_told_apart() {
    let mut source = photo(150, 110, 3, 1.0);
    let mut lost = Fake::new(2);
    lost.fail_at = Some(7);
    let mut nan = Fake::new(2);
    nan.broken = |out| out[1234] = f32::NAN;
    let mut short = Fake::new(2);
    short.broken = |out| {
        out.pop();
    };
    for mut fake in [lost, nan, short] {
        let done = enlarge(
            &mut source,
            &mut fake,
            cut(72, 72),
            (300, 220),
            &mut |_, _| true,
            &mut |_| Ok(()),
        );
        assert!(matches!(done, Err(Stop::Network)));
    }
    source.samples[7] = f32::NAN;
    let done = enlarge(
        &mut source,
        &mut Fake::new(2),
        cut(72, 72),
        (300, 220),
        &mut |_, _| true,
        &mut |_| Ok(()),
    );
    assert!(matches!(done, Err(Stop::Work(Error::Invalid(_)))));
}

/// La photo n'est lue que par morceaux, jamais entière.
#[test]
fn only_one_row_of_tiles_is_held() {
    struct Watched(Memory, u32);
    impl Rows for Watched {
        fn info(&self) -> Info {
            self.0.info
        }
        fn read(&mut self, y: u32, out: &mut [f32]) -> tp_image_core::Result<()> {
            self.1 = self.1.max((out.len() / self.0.info.row_len()) as u32);
            self.0.read(y, out)
        }
    }
    let mut source = Watched(photo(40, 1500, 3, 1.0), 0);
    let whole = Plan::new(source.info(), 80, 3000).unwrap();
    let c = cut(72, 72);
    enlarge(
        &mut source,
        &mut Fake::new(2),
        c,
        (80, 3000),
        &mut |_, _| true,
        &mut |_| Ok(()),
    )
    .unwrap();
    assert!(
        source.1 <= 512,
        "{} lignes, bande {}",
        source.1,
        whole.band()
    );
}
