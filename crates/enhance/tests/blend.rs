//! La promesse : une personne n'est jamais touchée, quoi que rende le modèle.

#![allow(clippy::unwrap_used)]

use serde_json::json;
use tp_enhance::blend::{Choice, Classic, STEPS, TARGET, choose, compose};
use tp_enhance::crown::{Crown, Scene};
use tp_image_core::color::{decode, encode};
use tp_image_core::geometry::Geometry;
use tp_image_core::raster::{Info, Memory, Rows, Space};
use tp_image_core::shield::Shield;

const PHOTO: (u32, u32) = (600, 400);

/// Décor plein de détails, un peu bruité.
fn photo(channels: u32) -> Memory {
    let mut samples = Vec::new();
    for y in 0..PHOTO.1 {
        for x in 0..PHOTO.0 {
            let (u, v) = (x as f32, y as f32);
            let grain = (x * 7919 + y * 104_729) % 97;
            let p = 0.45 + 0.15 * (u * 0.31).sin() * (v * 0.23).cos() + grain as f32 * 0.0003;
            samples.extend([decode(p), decode(p * 0.9), decode(p * 0.8)]);
            if channels == 4 {
                samples.push(if x < 100 { 0.0 } else { 1.0 });
            }
        }
    }
    let info = Info::new(PHOTO.0, PHOTO.1, channels, Space::LinearSrgb).unwrap();
    Memory { info, samples }
}

/// Une tête de 80 pixels de haut au centre.
fn head() -> Shield {
    let (w, h) = Shield::size_for(PHOTO.0, PHOTO.1).unwrap();
    let per = w as f32 / PHOTO.0 as f32;
    let cells = (0..w * h).map(|i| {
        let (x, y) = ((i % w) as f32 / per - 300.0, (i / w) as f32 / per - 200.0);
        let far = (x / 32.0).hypot(y / 40.0);
        ((1.15 - far) / 0.15 * 255.0).clamp(0.0, 255.0) as u8
    });
    Shield::new(w, h, cells.collect()).unwrap().completed()
}

fn geometry(a: serde_json::Value) -> Geometry {
    let a = serde_json::from_value(a).unwrap();
    Geometry::new(&a, PHOTO.0, PHOTO.1).unwrap()
}

/// Image « apprise » : la référence, dont le détail est multiplié par `gain`.
fn sharper(b: &Memory, gain: f32) -> Memory {
    let (w, n) = (b.info.width as usize, b.info.channels as usize);
    let h = b.info.height as usize;
    let at =
        |x: usize, y: usize, c: usize| encode(b.samples[(y.min(h - 1) * w + x.min(w - 1)) * n + c]);
    let mut samples = Vec::new();
    for y in 0..h {
        for x in 0..w {
            for c in 0..3 {
                let around = (0..25).map(|i| {
                    at(
                        (x + i % 5 * 2).saturating_sub(4),
                        (y + i / 5 * 2).saturating_sub(4),
                        c,
                    )
                });
                let soft = around.sum::<f32>() / 25.0;
                samples.push(decode(soft + (at(x, y, c) - soft) * gain));
            }
        }
    }
    Memory {
        info: Info::new(b.info.width, b.info.height, 3, b.info.space).unwrap(),
        samples,
    }
}

fn classic(source: &mut Memory, w: u32, h: u32) -> Memory {
    let mut rows = Classic::new(source, w, h).unwrap();
    let info = rows.info();
    let mut samples = vec![0.0; info.row_len() * h as usize];
    rows.read(0, &mut samples).unwrap();
    Memory { info, samples }
}

fn blend(
    scene: &Scene<'_>,
    b: &mut Memory,
    c: &mut Memory,
    strength: f32,
) -> (Choice, Vec<f32>, Option<f32>) {
    let choice = choose(scene, b, c, strength, &mut |_, _| true).unwrap();
    let mut out = Vec::new();
    let seam = compose(scene, b, c, choice, &mut |_, _| true, &mut |r| {
        out.extend_from_slice(r);
        Ok(())
    });
    (choice, out, seam.unwrap().seam)
}

fn bits(p: &[f32]) -> Vec<u32> {
    p.iter().map(|v| v.to_bits()).collect()
}

/// Compare chaque pixel d'une personne, et rend le nombre de pixels changés ailleurs.
fn untouched(scene: &Scene<'_>, b: &Memory, out: &[f32]) -> u64 {
    let n = b.info.channels as usize;
    let (mut held, mut changed) = (0, 0);
    for (i, (p, q)) in b.samples.chunks(n).zip(out.chunks(n)).enumerate() {
        let (x, y) = (i as u32 % b.info.width, i as u32 / b.info.width);
        if scene.covers(x, y) {
            assert_eq!(bits(p), bits(q), "{x} {y}");
            held += 1;
        } else if bits(p) != bits(q) {
            changed += 1;
        }
    }
    assert!(held > 1000, "{held}");
    changed
}

#[test]
fn a_person_is_never_touched_whatever_the_model_returns() {
    let hostile: [fn(usize, f32) -> f32; 5] = [
        |_, _| 1e30,
        |_, _| -1e30,
        |i, _| ((i * 7919) % 1000) as f32 - 500.0,
        |_, v| 1.0 - v,
        |_, _| f32::MIN_POSITIVE,
    ];
    let shapes = [
        json!({}),
        json!({"rotation_deg": 7.5, "flip_horizontal": true}),
        json!({"rotation_deg": 90, "perspective": {"horizontal": 20, "vertical": -30}}),
        json!({"crop": {"x": 0.3, "y": 0.25, "width": 0.5, "height": 0.6}}),
    ];
    let crown = Crown::new(&head(), PHOTO, 20.0).unwrap();
    for shape in shapes {
        let geometry = geometry(shape.clone());
        let size = geometry.size();
        // La photo développée : ici, un décor quelconque de la bonne taille.
        let mut developed = photo(3);
        developed
            .samples
            .truncate((size.width * size.height * 3) as usize);
        developed
            .samples
            .resize((size.width * size.height * 3) as usize, 0.3);
        developed.info = Info::new(size.width, size.height, 3, Space::LinearSrgb).unwrap();
        let mut b = classic(&mut developed, size.width * 2, size.height * 2);
        let scene = Scene {
            geometry: &geometry,
            photo: PHOTO,
            to: b.info,
            crown: Some(&crown),
        };
        for bad in hostile {
            let samples = b
                .samples
                .iter()
                .enumerate()
                .map(|(i, v)| bad(i, *v))
                .collect();
            let mut c = Memory {
                info: b.info,
                samples,
            };
            let (_, out, _) = blend(&scene, &mut b, &mut c, 1.0);
            untouched(&scene, &b, &out);
            // Même dosage forcé au plus fort, sans la mesure qui l'aurait baissé.
            let forced = Choice {
                most: 0.7,
                step: STEPS,
                grain: 0.05,
            };
            let mut out = Vec::new();
            compose(&scene, &mut b, &mut c, forced, &mut |_, _| true, &mut |r| {
                out.extend_from_slice(r);
                Ok(())
            })
            .unwrap();
            let changed = untouched(&scene, &b, &out);
            assert!(changed > 10_000, "{shape} {changed}");
        }
    }
}

#[test]
fn numbers_that_are_not_are_refused() {
    let mut source = photo(3);
    let mut b = classic(&mut source, 1200, 800);
    let geometry = geometry(json!({}));
    let crown = Crown::new(&head(), PHOTO, 20.0).unwrap();
    let scene = Scene {
        geometry: &geometry,
        photo: PHOTO,
        to: b.info,
        crown: Some(&crown),
    };
    let mut c = Memory {
        info: b.info,
        samples: b.samples.clone(),
    };
    c.samples[4321] = f32::NAN;
    assert!(choose(&scene, &mut b, &mut c, 1.0, &mut |_, _| true).is_err());
    let mut short = Memory {
        info: Info::new(1200, 799, 3, b.info.space).unwrap(),
        samples: b.samples.clone(),
    };
    assert!(choose(&scene, &mut b, &mut short, 1.0, &mut |_, _| true).is_err());
}

#[test]
fn the_dose_falls_until_the_seam_is_right() {
    let mut source = photo(3);
    let mut b = classic(&mut source, 1200, 800);
    let geometry = geometry(json!({}));
    let crown = Crown::new(&head(), PHOTO, 20.0).unwrap();
    let scene = Scene {
        geometry: &geometry,
        photo: PHOTO,
        to: b.info,
        crown: Some(&crown),
    };
    let mut last = STEPS + 1;
    for gain in [1.1, 1.6, 2.5, 5.0] {
        let mut c = sharper(&b, gain);
        let (choice, out, seam) = blend(&scene, &mut b, &mut c, 1.0);
        let seam = seam.unwrap();
        eprintln!(
            "détail ×{gain} : α {:.3}, raccord {seam:.3}, grain {:.4}",
            choice.alpha(),
            choice.grain
        );
        assert!(TARGET.contains(&seam), "×{gain} {seam}");
        assert!(choice.step <= last && choice.step > 0);
        last = choice.step;
        untouched(&scene, &b, &out);
    }
    assert!(last < STEPS, "un détail cinq fois plus fort se dose");
}

#[test]
fn the_strength_goes_down_to_the_classic_image() {
    let mut source = photo(3);
    let mut b = classic(&mut source, 1200, 800);
    let mut c = sharper(&b, 1.4);
    let geometry = geometry(json!({}));
    let crown = Crown::new(&head(), PHOTO, 20.0).unwrap();
    for crown in [Some(&crown), None] {
        let scene = Scene {
            geometry: &geometry,
            photo: PHOTO,
            to: b.info,
            crown,
        };
        let (choice, out, _) = blend(&scene, &mut b, &mut c, 0.0);
        assert_eq!(choice.alpha(), 0.0);
        assert_eq!(bits(&out), bits(&b.samples));
        let away = |out: &[f32]| {
            out.iter()
                .zip(&b.samples)
                .map(|(a, b)| f64::from((a - b).abs()))
                .sum::<f64>()
        };
        let (_, half, _) = blend(
            &scene,
            &mut Memory {
                info: b.info,
                samples: b.samples.clone(),
            },
            &mut c,
            0.5,
        );
        let (_, full, _) = blend(
            &scene,
            &mut Memory {
                info: b.info,
                samples: b.samples.clone(),
            },
            &mut c,
            1.0,
        );
        let ratio = away(&full) / away(&half);
        assert!((1.8..2.2).contains(&ratio), "{ratio}");
    }
}

#[test]
fn without_anybody_the_whole_detail_is_kept() {
    let mut source = photo(3);
    let mut b = classic(&mut source, 1200, 800);
    let mut c = sharper(&b, 4.0);
    let geometry = geometry(json!({}));
    let scene = Scene {
        geometry: &geometry,
        photo: PHOTO,
        to: b.info,
        crown: None,
    };
    let (choice, out, seam) = blend(&scene, &mut b, &mut c, 1.0);
    assert_eq!((choice.alpha(), choice.grain, seam), (1.0, 0.0, None));
    let worst = out
        .iter()
        .zip(&c.samples)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0, f32::max);
    assert!(worst < 1e-6, "{worst}");
}

#[test]
fn a_smoothed_background_gets_its_noise_back() {
    let mut source = photo(3);
    let mut b = classic(&mut source, 1200, 800);
    // Un modèle qui lisse un peu : la netteté reste dans la cible, le bruit manque.
    let mut c = sharper(&b, 0.75);
    let geometry = geometry(json!({}));
    let crown = Crown::new(&head(), PHOTO, 20.0).unwrap();
    let scene = Scene {
        geometry: &geometry,
        photo: PHOTO,
        to: b.info,
        crown: Some(&crown),
    };
    let (choice, out, seam) = blend(&scene, &mut b, &mut c, 1.0);
    assert!(choice.grain > 0.0, "{choice:?}");
    assert!(TARGET.contains(&seam.unwrap()), "{seam:?}");
    assert_eq!(
        bits(&out),
        bits(&blend(&scene, &mut b, &mut c, 1.0).1),
        "toujours le même grain"
    );
}

#[test]
fn what_is_transparent_stays_as_it_was() {
    let mut source = photo(4);
    let mut b = classic(&mut source, 1200, 800);
    let mut c = sharper(&b, 1.5);
    let geometry = geometry(json!({}));
    let scene = Scene {
        geometry: &geometry,
        photo: PHOTO,
        to: b.info,
        crown: None,
    };
    let (_, out, _) = blend(&scene, &mut b, &mut c, 1.0);
    let mut empty = 0;
    for (p, q) in b.samples.chunks(4).zip(out.chunks(4)) {
        assert_eq!(p[3].to_bits(), q[3].to_bits());
        if p[3] <= 0.0 {
            assert_eq!(bits(p), bits(q));
            empty += 1;
        }
    }
    assert!(empty > 100_000);
}

#[test]
fn a_moved_or_tinted_image_shows() {
    let mut source = photo(3);
    let mut b = classic(&mut source, 1200, 800);
    let geometry = geometry(json!({}));
    let crown = Crown::new(&head(), PHOTO, 20.0).unwrap();
    let scene = Scene {
        geometry: &geometry,
        photo: PHOTO,
        to: b.info,
        crown: Some(&crown),
    };
    let none = Choice {
        most: 0.7,
        step: 0,
        grain: 0.0,
    };
    let mut read = |c: &mut Memory| {
        let measured = compose(&scene, &mut b, c, none, &mut |_, _| true, &mut |_| Ok(()));
        measured.unwrap().drift
    };
    let mut same = classic(&mut source, 1200, 800);
    assert_eq!(read(&mut same).worst, 0.0);
    let mut sharp = sharper(&same, 1.5);
    let honest = read(&mut sharp);
    let mut tinted = sharp.samples.clone();
    tinted.iter_mut().step_by(3).for_each(|v| *v *= 1.15);
    let tinted = read(&mut Memory {
        info: sharp.info,
        samples: tinted,
    });
    let mut moved = same.samples.clone();
    moved.rotate_left(16 * 3);
    let moved = read(&mut Memory {
        info: sharp.info,
        samples: moved,
    });
    eprintln!("fidèle {honest:?}, teintée {tinted:?}, déplacée {moved:?}");
    assert!(honest.mean < 0.004 && tinted.mean > 0.02 && moved.mean > 0.01);
}
