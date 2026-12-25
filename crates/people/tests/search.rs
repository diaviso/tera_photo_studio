//! L'analyse entière, sur des photos peintes : un visage est un rectangle rouge, un corps un
//! rectangle bleu, des cheveux un rectangle vert. De faux modèles retrouvent ces couleurs
//! dans les pixels qu'ils reçoivent, avec les limites des vrais, et répondent dans leur
//! format. Tout le chemin est donc essayé, sauf les modèles eux-mêmes.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use tp_image_core::mask::Shade;
use tp_image_core::shield::Shield;
use tp_people::cover::{Ellipse, Zones, draw};
use tp_people::coverage::{Evidence, Verdict, is_clear};
use tp_people::faces::{Abnormal, Tensor, detector};
use tp_people::found::Found;
use tp_people::picture::Picture;
use tp_people::search::{Analysis, Answer, Networks, outputs, responds};
use tp_people::{analyse, check, confirmed, nobody};
use tp_protocol::ai_worker::ModelRole::{self, FacesBlazeface, FacesYunet, HeadParts, Persons};
use tp_protocol::ai_worker::{LoadState, ModelStatus};
use tp_protocol::common::CoverageState::{NoneFound, Reliable, Uncertain};

const GREY: [u8; 3] = [90, 90, 90];
const FACE: [u8; 3] = [250, 30, 30];
/// Visage de profil ou dans l'ombre : le détecteur hésite.
const DOUBT: [u8; 3] = [200, 30, 30];
/// Feuillage ou étiquette : un visage douteux de loin, plus rien de près.
const LURE: [u8; 3] = [170, 30, 30];
const BODY: [u8; 3] = [30, 30, 250];
const HAIR: [u8; 3] = [30, 250, 30];
const MARGIN: f64 = 0.12;

/// Rectangle : gauche, haut, largeur et hauteur, en pixels.
type Block = [u32; 4];

#[derive(Clone)]
struct Scene {
    size: (u32, u32),
    blocks: Vec<([u8; 3], Block)>,
}

impl Scene {
    fn new(width: u32, height: u32) -> Self {
        Self {
            size: (width, height),
            blocks: Vec::new(),
        }
    }

    fn with(mut self, colour: [u8; 3], block: Block) -> Self {
        self.blocks.push((colour, block));
        self
    }

    /// Debout, tête comprise : un corps, et le visage en haut au milieu.
    fn person(self, x: u32, y: u32, head: u32) -> Self {
        let wide = head * 78 / 100;
        self.with(BODY, [x, y, head * 2, head * 7])
            .with(FACE, [x + head - wide / 2, y + head / 3, wide, head])
    }

    fn photo(&self) -> Picture {
        let (width, height) = self.size;
        let mut rgb: Vec<u8> = GREY.repeat((width * height) as usize);
        for (colour, [x, y, w, h]) in &self.blocks {
            for row in *y..(y + h).min(height) {
                for column in *x..(x + w).min(width) {
                    let at = ((row * width + column) * 3) as usize;
                    rgb[at..at + 3].copy_from_slice(colour);
                }
            }
        }
        Picture::new(width, height, rgb).unwrap()
    }

    fn faces(&self) -> Vec<Block> {
        let red = |c: &[u8; 3]| *c == FACE || *c == DOUBT;
        let faces = self.blocks.iter().filter(|(c, _)| red(c));
        faces.map(|(_, b)| *b).collect()
    }

    fn evidence<'a>(&self, out: &'a Analysis) -> Evidence<'a> {
        Evidence {
            size: self.size,
            faces: &out.faces,
            persons: &out.persons,
            models: &out.models,
        }
    }
}

/// Panne simulée d'un modèle.
#[derive(Clone, Copy)]
enum Fault {
    Refuses,
    NotANumber,
    WrongShape,
    Silent,
}

struct Fake {
    models: Vec<ModelStatus>,
    /// Modèle, exécutions réussies avant la panne, et sorte de panne.
    fault: Option<(ModelRole, usize, Fault)>,
    calls: usize,
    /// Modèle dont le moteur perd une réponse en route.
    loses: Option<ModelRole>,
}

fn fake(roles: &[ModelRole]) -> Fake {
    let ready = |role: &ModelRole| ModelStatus {
        role: *role,
        state: LoadState::Ready,
    };
    Fake {
        models: roles.iter().map(ready).collect(),
        fault: None,
        calls: 0,
        loses: None,
    }
}

/// Taches d'une image : gauche, haut, largeur et hauteur.
fn spots(width: usize, mut wanted: Vec<bool>) -> Vec<[usize; 4]> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(start) = wanted[from..].iter().position(|w| *w).map(|i| from + i) {
        from = start + 1;
        wanted[start] = false;
        let mut next = vec![start];
        let [mut x0, mut y0, mut x1, mut y1] = [usize::MAX, usize::MAX, 0, 0];
        while let Some(i) = next.pop() {
            let (x, y) = (i % width, i / width);
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
            let sides = [
                (x > 0).then(|| i - 1),
                (x + 1 < width).then_some(i + 1),
                i.checked_sub(width),
                (i + width < wanted.len()).then_some(i + width),
            ];
            for i in sides.into_iter().flatten() {
                if std::mem::take(&mut wanted[i]) {
                    next.push(i);
                }
            }
        }
        out.push([x0, y0, x1 + 1 - x0, y1 + 1 - y0]);
    }
    out
}

/// Visages d'une entrée en rouge, vert et bleu, sur fond noir : place et confiance. Un visage
/// coupé par le bord est vu en partie, et mal ; une bande étroite n'a pas l'air d'un visage.
/// `limits` : du plus petit visage vu au plus grand, en pixels.
fn visible(
    width: usize,
    pixels: &[[f32; 3]],
    limits: std::ops::RangeInclusive<usize>,
) -> Vec<([usize; 4], f32)> {
    let filled = |p: &&[f32; 3]| **p != [0.0; 3];
    let inner = pixels[..width].iter().take_while(filled).count();
    let rows = pixels.iter().step_by(width).take_while(filled).count();
    let red = |[r, g, b]: &[f32; 3]| *r > 150.0 && *g < 60.0 && *b < 60.0;
    let mut out = Vec::new();
    for s in spots(width, pixels.iter().map(red).collect()) {
        let [x, y, w, h] = s;
        let (long, short) = (w.max(h), w.min(h));
        if long <= *limits.end() && short >= *limits.start() && long <= 3 * short {
            let cut = x == 0 || y == 0 || x + w == inner || y + h == rows;
            let red = pixels[(y + h / 2) * width + x + w / 2][0];
            if red < 185.0 && long > 34 {
                continue;
            }
            let sure = red > 230.0;
            out.push((
                s,
                if cut {
                    0.45
                } else if sure {
                    0.95
                } else {
                    0.6
                },
            ));
        }
    }
    out
}

fn tensor(name: &str, shape: &[usize], values: Vec<f32>) -> Tensor {
    Tensor {
        name: name.into(),
        shape: shape.to_vec(),
        values,
    }
}

fn yunet(input: &Tensor) -> Vec<Tensor> {
    let [1, 3, height, width] = input.shape[..] else {
        panic!("{:?}", input.shape);
    };
    assert!(input.name == "input" && height % 32 == 0 && width % 32 == 0);
    // Plans bleu, vert, rouge.
    let n = width * height;
    let v = &input.values;
    let pixels: Vec<_> = (0..n).map(|i| [v[2 * n + i], v[n + i], v[i]]).collect();
    let mut out = Vec::new();
    for s in [8, 16, 32] {
        let n = width / s * (height / s);
        for (name, k) in [("cls", 1), ("obj", 1), ("bbox", 4), ("kps", 10)] {
            out.push(tensor(&format!("{name}_{s}"), &[1, n, k], vec![0.0; n * k]));
        }
    }
    for ([x, y, w, h], score) in visible(width, &pixels, 9..=300) {
        let (cx, cy) = (x as f32 + w as f32 / 2.0, y as f32 + h as f32 / 2.0);
        // Deux échelles de cases voient le même visage, comme avec le vrai modèle.
        for (table, s) in [(0, 8.0f32), (4, 16.0)] {
            let (column, line) = ((cx / s) as usize, (cy / s) as usize);
            let i = line * (width / s as usize) + column;
            if score > out[table].values[i] {
                out[table].values[i] = score;
                out[table + 1].values[i] = score;
                let place = [cx / s - column as f32, cy / s - line as f32];
                let shape = [place[0], place[1], (w as f32 / s).ln(), (h as f32 / s).ln()];
                out[table + 2].values[i * 4..][..4].copy_from_slice(&shape);
            }
        }
    }
    out
}

fn blazeface(input: &Tensor) -> Vec<Tensor> {
    assert_eq!(input.name, "image");
    assert_eq!(input.shape, [1, 192, 192, 3]);
    // Rouge, vert, bleu, de −1 à 1.
    let byte = |v: &f32| (v * 127.5 + 127.5).round();
    let pixels = input
        .values
        .chunks(3)
        .map(|p| [byte(&p[0]), byte(&p[1]), byte(&p[2])]);
    let pixels: Vec<_> = pixels.collect();
    let n = 48 * 48;
    let mut scores = vec![-30.0f32; n];
    let mut boxes = vec![0.0f32; n * 16];
    for ([x, y, w, h], score) in visible(192, &pixels, 9..=192) {
        let (cx, cy) = (x as f32 + w as f32 / 2.0, y as f32 + h as f32 / 2.0);
        let (column, line) = ((cx / 4.0) as usize, (cy / 4.0) as usize);
        let i = line * 48 + column;
        scores[i] = scores[i].max((score / (1.0 - score)).ln());
        let place = [column, line].map(|cell| (cell as f32 + 0.5) * 4.0);
        let shape = [
            cx - place[0],
            cy - place[1],
            w as f32 / 1.25,
            h as f32 / 1.25,
        ];
        boxes[i * 16..][..4].copy_from_slice(&shape);
    }
    vec![
        tensor("boxes", &[1, n, 16], boxes),
        tensor("scores", &[1, n, 1], scores),
    ]
}

/// Toute tache vive d'au moins 12 pixels est une personne.
fn yolox(input: &Tensor) -> Vec<Tensor> {
    assert_eq!(input.name, "images");
    assert_eq!(input.shape, [1, 3, 640, 640]);
    let n = 640 * 640;
    let vivid = |i: usize| (0..3).any(|c| input.values[c * n + i] > 170.0);
    let mut values = vec![0.0f32; 8400 * 85];
    for [x, y, w, h] in spots(640, (0..n).map(vivid).collect()) {
        if w.max(h) < 12 {
            continue;
        }
        let (cx, cy) = (x as f32 + w as f32 / 2.0, y as f32 + h as f32 / 2.0);
        let (column, line) = ((cx / 8.0) as usize, (cy / 8.0) as usize);
        let row = &mut values[(line * 80 + column) * 85..][..85];
        row[0] = cx / 8.0 - column as f32;
        row[1] = cy / 8.0 - line as f32;
        row[2] = (w as f32 / 8.0).ln();
        row[3] = (h as f32 / 8.0).ln();
        (row[4], row[5]) = (0.95, 0.95);
    }
    vec![tensor("output", &[1, 8400, 85], values)]
}

fn parts(input: &Tensor) -> Vec<Tensor> {
    assert_eq!(input.name, "input_29");
    assert_eq!(input.shape, [1, 256, 256, 3]);
    let row = |p: &[f32]| {
        let [red, green, blue] = [0, 1, 2].map(|c| p[c] > 0.2);
        let class = match (red, green, blue) {
            (true, false, false) => 3,
            (false, true, false) => 1,
            (false, false, true) => 4,
            _ => 0,
        };
        let mut out = [0.0f32; 6];
        out[class] = 8.0;
        out
    };
    let values = input.values.chunks(3).flat_map(row).collect();
    vec![tensor("Identity", &[1, 256, 256, 6], values)]
}

impl Networks for Fake {
    fn models(&self) -> Vec<ModelStatus> {
        self.models.clone()
    }

    fn run(&mut self, role: ModelRole, input: Tensor) -> Answer {
        assert_eq!(input.values.len(), input.shape.iter().product::<usize>());
        let mut out = match role {
            FacesYunet => yunet(&input),
            FacesBlazeface => blazeface(&input),
            Persons => yolox(&input),
            HeadParts => parts(&input),
        };
        // Comme le vrai moteur : les autres sorties, dont les repères, ne sont jamais lues.
        out.retain(|t| outputs(role).contains(&t.name.as_str()));
        assert_eq!(out.len(), outputs(role).len());
        if let Some((_, after, fault)) = self.fault.filter(|f| f.0 == role) {
            self.calls += 1;
            if self.calls > after {
                match fault {
                    Fault::Refuses => return Err(Abnormal),
                    Fault::NotANumber => out[0].values[3] = f32::NAN,
                    Fault::WrongShape => out[0].shape.truncate(1),
                    Fault::Silent => out.clear(),
                }
            }
        }
        Ok(out)
    }

    fn run_all(&mut self, role: ModelRole, inputs: Vec<Tensor>) -> Vec<Answer> {
        let mut out: Vec<Answer> = inputs.into_iter().map(|i| self.run(role, i)).collect();
        if self.loses == Some(role) {
            out.pop();
        }
        out
    }
}

const PAIR: [ModelRole; 2] = [FacesYunet, Persons];
const FULL: [ModelRole; 4] = [FacesYunet, FacesBlazeface, Persons, HeadParts];

/// L'analyse, puis le contrôle du cœur, qui rend la carte à garder.
fn run_with(scene: &Scene, fake: &mut Fake) -> Analysis {
    let mut out = analyse(scene.photo(), fake, MARGIN, &mut |_, _, _| true).unwrap();
    assert!(
        !out.shield.is_complete(),
        "le moteur ne complète jamais la carte"
    );
    let state = out.verdict.state;
    let shield = out.shield.clone();
    let (verdict, shield) = check(&scene.evidence(&out), MARGIN, state, shield).unwrap();
    assert_eq!(verdict, out.verdict);
    assert_eq!(shield.is_complete(), state == Reliable);
    out.shield = shield;
    out
}

fn run(scene: &Scene, roles: &[ModelRole]) -> Analysis {
    run_with(scene, &mut fake(roles))
}

/// Chaque point du rectangle est protégé exactement.
fn is_protected(scene: &Scene, shield: &Shield, [x, y, w, h]: Block) -> bool {
    let shade = Shade::guard(shield);
    let at = |from: u32, length: u32, i: u32, all: u32| {
        ((f64::from(from) + f64::from(length) * f64::from(i) / 12.0) / f64::from(all)) as f32
    };
    (0..=12).all(|i| {
        let u = at(x, w, i, scene.size.0);
        (0..=12).all(|j| shade.at(u, at(y, h, j, scene.size.1)) == 1.0)
    })
}

fn found(scene: &Scene, out: &Analysis, [x, y, w, h]: Block) -> Option<Found> {
    let across = |v: u32| f64::from(v) / f64::from(scene.size.0);
    let down = |v: u32| f64::from(v) / f64::from(scene.size.1);
    let real = Found::new(across(x), down(y), across(w), down(h), 1.0).unwrap();
    out.faces.iter().find(|f| f.likeness(&real) > 0.6).copied()
}

/// Visages de 16 à 900 pixels, posés sur les jointures des fenêtres et ailleurs.
/// Le visage douteux que rien ne confirme de près ne compte plus, mais reste protégé.
#[test]
fn a_lure_does_not_count_but_stays_protected() {
    let lures = |mut scene: Scene| {
        for i in 0..6 {
            scene = scene.with(LURE, [60 + i * 130, 700, 24, 30]);
        }
        scene
    };
    for role in [FacesYunet, FacesBlazeface] {
        let look = |scene: &Scene, after: usize| {
            let mut net = fake(&[role, Persons, HeadParts]);
            net.fault = Some((role, after, Fault::Silent));
            let out = analyse(scene.photo(), &mut net, MARGIN, &mut |_, _, _| true).unwrap();
            (out, net.calls)
        };
        let empty = lures(Scene::new(1200, 900));
        let (out, calls) = look(&empty, usize::MAX);
        assert_eq!(out.verdict.state, NoneFound, "{role:?}");
        assert!(out.faces.is_empty());
        let shade = Shade::guard(&out.shield.clone().completed());
        assert_eq!(shade.at(72.0 / 1200.0, 715.0 / 900.0), 1.0);
        assert_eq!(shade.at(0.5, 0.1), 0.0);

        // Panne pendant ce second regard : le doute reste, et l'appareil est dit en panne.
        let (out, _) = look(&empty, calls - 1);
        assert_eq!(out.verdict.state, Uncertain);
        assert!(!out.faces.is_empty());

        // Un vrai visage douteux, lui, compte toujours.
        let (out, _) = look(&empty.clone().with(DOUBT, [500, 300, 24, 30]), usize::MAX);
        assert_eq!(out.verdict.state, Uncertain);
        let real = Found::new(500.0 / 1200.0, 300.0 / 900.0, 0.02, 30.0 / 900.0, 1.0).unwrap();
        assert!(!out.faces.is_empty());
        assert!(out.faces.iter().all(|f| real.holds(f.center())));

        let portrait = lures(Scene::new(1200, 900)).person(300, 100, 60);
        let (out, _) = look(&portrait, usize::MAX);
        assert_eq!(out.verdict.state, Reliable);
        let shade = Shade::guard(&out.shield.clone().completed());
        assert_eq!(shade.at(72.0 / 1200.0, 715.0 / 900.0), 1.0);
    }
}

#[test]
fn no_face_is_lost_where_windows_meet() {
    let detectors: [&[ModelRole]; 3] = [
        &PAIR,
        &[FacesBlazeface, Persons],
        &[FacesYunet, FacesBlazeface, Persons],
    ];
    let seams = [(480, 480), (640, 300), (128, 128), (1920, 407), (1000, 640)];
    let heads = [16u32, 22, 40, 75, 128, 159, 161, 300, 600, 900];
    for (i, head) in heads.into_iter().enumerate() {
        for (j, (x, y)) in seams.into_iter().enumerate() {
            let shift = (i as u32 * 7 + j as u32 * 13) % head;
            let place = |v: u32, n: u32| v.saturating_sub(shift).clamp(64, n - head - 64);
            let block = [place(x, 2560), place(y, 1400), head * 78 / 100, head];
            let scene = Scene::new(2560, 1400).with(FACE, block);
            let roles = detectors[(i + j) % 3];
            let out = run(&scene, roles);
            let clear = found(&scene, &out, block).is_some_and(|f| is_clear(&f, scene.size));
            assert!(clear, "{block:?} {roles:?} {:?}", out.faces);
            assert_eq!(out.verdict.state, Reliable, "{block:?} {:?}", out.faces);
            assert!(is_protected(&scene, &out.shield, block));
            assert_eq!(out.faces.len(), 1, "{block:?} {roles:?} {:?}", out.faces);
        }
    }
}

#[test]
fn a_single_person_is_reliable_and_the_background_is_free() {
    let scene = Scene::new(1800, 1200).person(1300, 100, 150);
    for roles in [&PAIR[..], &FULL[..]] {
        let out = run(&scene, roles);
        assert_eq!(out.verdict.state, Reliable, "{:?}", out.verdict);
        assert_eq!((out.faces.len(), out.persons.len()), (1, 1));
        for block in scene.faces() {
            assert!(is_protected(&scene, &out.shield, block));
        }
        assert_eq!(Shade::guard(&out.shield).at(0.6, 0.95), 0.0);
    }
    // À deux, tout est protégé ; une fois confirmé, le décor se libère et les têtes jamais.
    let scene = scene.person(100, 200, 120);
    for roles in [&PAIR[..], &FULL[..]] {
        let out = run(&scene, roles);
        assert_eq!(out.verdict.reasons, ["coverage.several_people"]);
        assert_eq!((out.faces.len(), out.persons.len()), (2, 2));
        assert!(is_protected(&scene, &out.shield, [0, 0, 1800, 1200]));
        let sure = confirmed(&out.shield, scene.size, &[], MARGIN).unwrap();
        for block in scene.faces() {
            assert!(is_protected(&scene, &sure, block));
        }
        assert_eq!(Shade::guard(&sure).at(0.6, 0.95), 0.0);
    }
}

#[test]
fn nobody_found_still_protects_everything_until_confirmed() {
    let scene = Scene::new(1500, 1000);
    let out = run(&scene, &FULL);
    assert_eq!(out.verdict.state, NoneFound);
    assert!(out.shield.is_empty());
    assert!(is_protected(&scene, &out.shield, [0, 0, 1500, 1000]));
    let free = nobody(&scene.evidence(&out)).unwrap();
    assert_eq!(Shade::guard(&free).at(0.5, 0.5), 0.0);
    // Impossible si quelqu'un a été vu.
    let scene = scene.person(500, 200, 60);
    assert!(nobody(&scene.evidence(&run(&scene, &PAIR))).is_err());
}

#[test]
fn a_person_seen_from_behind_is_never_forgotten() {
    // Seule, puis à côté de quelqu'un de face.
    let back = [1100, 200, 200, 700];
    let alone = Scene::new(1600, 1000).with(BODY, back);
    let beside = Scene::new(1600, 1000)
        .person(200, 200, 100)
        .with(BODY, back);
    let several = "coverage.several_people";
    for (scene, more) in [(alone, None), (beside, Some(several))] {
        let out = run(&scene, &FULL);
        assert_eq!(out.verdict.state, Uncertain);
        let reasons: Vec<_> = Some("coverage.person_without_clear_face")
            .into_iter()
            .chain(more)
            .collect();
        assert_eq!(out.verdict.reasons, reasons);
        // Toute la photo d'abord ; puis, une fois confirmée, tout le haut du corps.
        assert!(is_protected(&scene, &out.shield, [0, 0, 1600, 1000]));
        let sure = confirmed(&out.shield, scene.size, &[], MARGIN).unwrap();
        assert!(is_protected(&scene, &sure, [1100, 200, 200, 180]));
        assert_eq!(Shade::guard(&sure).at(0.45, 0.97), 0.0);
    }
}

/// Trois personnes : l'utilisateur regarde, mais tout est déjà dessiné pour lui.
#[test]
fn a_family_waits_for_a_look() {
    let scene = Scene::new(1800, 1200)
        .person(100, 200, 120)
        .person(700, 300, 90)
        .person(1300, 100, 150);
    let out = run(&scene, &FULL);
    assert_eq!(out.verdict.reasons, ["coverage.several_people"]);
    assert!(is_protected(&scene, &out.shield, [0, 0, 1800, 1200]));
    let sure = confirmed(&out.shield, scene.size, &[], MARGIN).unwrap();
    for block in scene.faces() {
        assert!(is_protected(&scene, &sure, block));
    }
    assert_eq!(Shade::guard(&sure).at(0.6, 0.95), 0.0);
}

#[test]
fn a_crowd_is_uncertain_but_every_face_has_its_zone() {
    let mut scene = Scene::new(3000, 1600);
    for i in 0..60 {
        let (x, y) = (60 + i % 12 * 245, 60 + i / 12 * 300);
        scene = scene.with(FACE, [x, y, 31, 40]);
    }
    let out = run(&scene, &PAIR);
    assert_eq!((out.verdict.state, out.faces.len()), (Uncertain, 60));
    assert_eq!(
        out.verdict.reasons,
        ["coverage.several_people", "coverage.crowd"]
    );
    let sure = confirmed(&out.shield, scene.size, &[], MARGIN).unwrap();
    for block in scene.faces() {
        assert!(is_protected(&scene, &sure, block));
    }
    assert_eq!(Shade::guard(&sure).at(0.5, 0.99), 0.0);
}

#[test]
fn a_doubtful_profile_never_makes_a_photo_reliable_alone() {
    let scene = Scene::new(1600, 1000).with(DOUBT, [400, 300, 80, 130]);
    let out = run(&scene, &PAIR);
    assert_eq!(out.verdict.state, Uncertain);
    assert!(out.verdict.reasons.contains(&"coverage.no_clear_face"));
    // Petit, à côté de quelqu'un de net : accepté, et protégé comme lui.
    let doubt = [400, 300, 14, 18];
    let scene = Scene::new(1600, 1000)
        .with(DOUBT, doubt)
        .person(1000, 200, 110);
    let out = run(&scene, &PAIR);
    assert_eq!((out.verdict.state, out.faces.len()), (Reliable, 2));
    assert!(!is_clear(&found(&scene, &out, doubt).unwrap(), scene.size));
    assert!(is_protected(&scene, &out.shield, doubt));
}

#[test]
fn a_tiny_face_is_never_trusted() {
    // 9 pixels de large : vu, mais trop petit pour être cru.
    let tiny = [1201, 700, 9, 13];
    let scene = Scene::new(2600, 1500).with(FACE, tiny);
    let out = run(&scene, &[FacesYunet, FacesBlazeface, Persons]);
    assert_eq!((out.verdict.state, out.faces.len()), (Uncertain, 1));
    let sure = confirmed(&out.shield, scene.size, &[], MARGIN).unwrap();
    assert!(is_protected(&scene, &sure, tiny));
    // 6 pixels : personne ne le voit, mais son corps le trahit.
    let scene = Scene::new(2600, 1500).person(1200, 700, 8);
    let out = run(&scene, &PAIR);
    assert_eq!((out.verdict.state, out.faces.len()), (Uncertain, 0));
}

#[test]
fn any_broken_model_keeps_the_whole_photo_protected() {
    let scene = Scene::new(1500, 900)
        .person(300, 100, 100)
        .person(900, 150, 80);
    let whole = [0, 0, 1500, 900];
    // Sans panne, un seul doute : elles sont deux.
    let sound = |v: &Verdict| v.reasons == ["coverage.several_people"];
    assert!(sound(&run(&scene, &FULL).verdict));
    let faults = [
        Fault::Refuses,
        Fault::NotANumber,
        Fault::WrongShape,
        Fault::Silent,
    ];
    for role in FULL {
        for after in [0, 1, 3] {
            for fault in faults {
                let mut fake = fake(&FULL);
                fake.fault = Some((role, after, fault));
                let out = run_with(&scene, &mut fake);
                let ran = fake.calls > after;
                let failed = |m: &ModelStatus| m.role == role && m.state == LoadState::Failed;
                assert_eq!(out.models.iter().any(failed), ran);
                // Rien n'est redemandé à un modèle en panne, une fois ses fenêtres rendues.
                let together = detector(role).map_or(1, |d| d.together());
                assert!(!ran || fake.calls <= (after + 1).next_multiple_of(together));
                // Sans contour, l'enveloppe large ; jamais moins que les têtes.
                let kept = role == HeadParts || !ran;
                assert_eq!(sound(&out.verdict), kept);
                assert!(is_protected(&scene, &out.shield, whole));
                for block in scene.faces() {
                    assert!(is_protected(&scene, &out.shield, block));
                }
            }
        }
    }
    for missing in FULL {
        for state in [LoadState::Missing, LoadState::Refused, LoadState::Failed] {
            let mut fake = fake(&FULL);
            for m in fake.models.iter_mut().filter(|m| m.role == missing) {
                m.state = state;
            }
            let out = run_with(&scene, &mut fake);
            let kept = missing == HeadParts;
            assert_eq!(sound(&out.verdict), kept, "{missing:?} {state:?}");
        }
    }
    // Aucun modèle du tout.
    let out = run(&scene, &[]);
    assert_eq!(
        (out.verdict.state, out.shield.is_empty()),
        (Uncertain, true)
    );
    assert!(is_protected(&scene, &out.shield, whole));
}

/// Une réponse perdue est une panne, jamais une fenêtre sans personne.
#[test]
fn a_lost_answer_is_a_failure() {
    let scene = Scene::new(1500, 900).person(300, 100, 100);
    let roles = [FacesYunet, FacesBlazeface, Persons];
    for role in roles {
        let mut fake = fake(&roles);
        fake.loses = Some(role);
        let out = run_with(&scene, &mut fake);
        let state = |m: &&ModelStatus| m.role == role;
        let status = out.models.iter().find(state).unwrap();
        assert_eq!(status.state, LoadState::Failed);
        assert_eq!(out.verdict.state, Uncertain);
    }
}

#[test]
fn a_model_is_tried_before_the_first_photo() {
    for role in FULL {
        assert!(responds(role, &mut fake(&FULL)), "{role:?}");
        for fault in [
            Fault::Refuses,
            Fault::NotANumber,
            Fault::WrongShape,
            Fault::Silent,
        ] {
            let mut fake = fake(&FULL);
            fake.fault = Some((role, 0, fault));
            assert!(!responds(role, &mut fake), "{role:?}");
        }
    }
}

/// Les cheveux reconnus sont suivis ; le reste de l'enveloppe large redevient libre.
#[test]
fn recognised_hair_is_followed_beyond_the_smallest_envelope() {
    let hair = [620, 180, 360, 330];
    let scene = Scene::new(1600, 1200)
        .with(BODY, [560, 460, 480, 700])
        .with(HAIR, hair)
        .with(FACE, [720, 300, 156, 200]);
    let without = run(&scene, &PAIR);
    let with = run(&scene, &FULL);
    assert_eq!(
        (without.verdict.state, with.verdict.state),
        (Reliable, Reliable)
    );
    assert!(is_protected(&scene, &with.shield, hair));
    let area = |s: &Shield| s.cells().iter().filter(|c| **c == 255).count();
    assert!(area(&with.shield) < area(&without.shield));
}

#[test]
fn two_detectors_never_protect_less_than_one() {
    let scene = Scene::new(2200, 1300)
        .person(100, 200, 100)
        .with(DOUBT, [900, 300, 60, 90])
        .with(FACE, [1500, 600, 200, 260]);
    let one = run(&scene, &[FacesYunet, Persons]).shield;
    let other = run(&scene, &[FacesBlazeface, Persons]).shield;
    let both = run(&scene, &[FacesYunet, FacesBlazeface, Persons]).shield;
    for part in [one, other] {
        assert!(both.cells().iter().zip(part.cells()).all(|(a, b)| a >= b));
    }
}

#[test]
fn the_same_photo_gives_the_same_bytes() {
    let scene = Scene::new(1700, 1100)
        .person(100, 200, 100)
        .person(900, 100, 130)
        .with(DOUBT, [600, 700, 50, 70]);
    let once = |threads: usize| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build();
        let out = pool.unwrap().install(|| run(&scene, &FULL));
        (out.shield.encode(), out.faces, out.persons, out.verdict)
    };
    let first = once(1);
    assert_eq!(once(1), first);
    assert_eq!(once(7), first);
}

#[test]
fn progress_never_lies_and_cancelling_stops_at_once() {
    let scene = Scene::new(1700, 1100)
        .person(100, 200, 100)
        .person(900, 100, 130);
    let mut steps = Vec::new();
    let mut note = |phase, done, total| {
        steps.push((phase, done, total));
        true
    };
    analyse(scene.photo(), &mut fake(&FULL), MARGIN, &mut note).unwrap();
    let phases: Vec<_> = steps.chunk_by(|a, b| a.0 == b.0).collect();
    assert_eq!(phases.len(), 2);
    for phase in phases {
        let done: Vec<u32> = phase.iter().map(|s| s.1).collect();
        assert!(done[0] > 0 && done.is_sorted_by(|a, b| a < b));
        assert!(phase.iter().all(|s| Some(&s.2) == done.last()));
    }
    for stop in [1, 5, steps.len() / 2, steps.len()] {
        let mut left = stop;
        let mut count = |_, _, _| {
            left -= 1;
            left > 0
        };
        let out = analyse(scene.photo(), &mut fake(&FULL), MARGIN, &mut count);
        assert!(matches!(out, Err(tp_image_core::Error::Cancelled)));
        assert_eq!(left, 0);
    }
}

#[test]
fn strange_sizes_are_analysed_too() {
    for (w, h) in [
        (1, 1),
        (1, 900),
        (4096, 1),
        (33, 4096),
        (4096, 512),
        (31, 33),
    ] {
        let out = run(&Scene::new(w, h), &FULL);
        let ribbon = w.max(h) > 8 * w.min(h);
        assert_eq!(
            out.verdict.state,
            if ribbon { Uncertain } else { NoneFound },
            "{w} × {h}"
        );
    }
    // Un long panorama : des personnes entières, même là où les vues se coupent.
    for x in (100..3700).step_by(300) {
        let scene = Scene::new(4000, 700).person(x, 150, 60);
        let out = run(&scene, &PAIR);
        assert_eq!((out.verdict.state, out.persons.len()), (Reliable, 1), "{x}");
        let scene = scene.with(BODY, [(x + 1500) % 3800, 200, 120, 420]);
        assert_eq!(run(&scene, &PAIR).verdict.state, Uncertain);
    }
}

/// Le cœur refuse toute carte et tout état qui ne suivent pas des zones annoncées.
#[test]
fn the_core_catches_a_lying_engine() {
    let scene = Scene::new(1500, 1000).person(300, 100, 100);
    let out = analyse(scene.photo(), &mut fake(&FULL), MARGIN, &mut |_, _, _| true).unwrap();
    let e = scene.evidence(&out);
    let accepts = |state, shield: Shield| check(&e, MARGIN, state, shield).is_ok();
    assert!(accepts(Reliable, out.shield.clone()));
    let (w, h) = out.shield.size();
    let changed = |change: &dyn Fn(&mut Vec<u8>)| {
        let mut cells = out.shield.cells().to_vec();
        change(&mut cells);
        Shield::new(w, h, cells).unwrap()
    };
    // Vide, ou affaiblie d'une seule cellule au milieu d'un visage.
    assert!(!accepts(Reliable, changed(&|c| c.fill(0))));
    let [cx, cy] = out.faces[0].center();
    let middle = (cy * f64::from(h)) as usize * w as usize + (cx * f64::from(w)) as usize;
    assert!(!accepts(Reliable, changed(&|c| c[middle] = 254)));
    // Déclarée suffisante par le moteur : ce n'est pas à lui de le dire.
    assert!(!accepts(Reliable, out.shield.clone().completed()));
    // Un autre état que celui des zones.
    assert!(!accepts(NoneFound, out.shield.clone()));
    assert!(!accepts(Uncertain, out.shield.clone()));
    // Un visage de plus dans les zones, absent de la carte.
    let hidden = Found::new(0.8, 0.8, 0.05, 0.08, 0.9).unwrap();
    let more = [out.faces.clone(), vec![hidden]].concat();
    let more = Evidence { faces: &more, ..e };
    assert!(check(&more, MARGIN, Reliable, out.shield.clone()).is_err());
    // La carte d'une photo d'une autre forme.
    let other = draw((900, 1000), &Zones::default(), MARGIN).unwrap();
    assert!(!accepts(Reliable, other));
    // Une photo incertaine le reste, avec une carte qui protège tout.
    let back = Scene::new(1500, 1000).with(BODY, [500, 100, 200, 700]);
    let doubt = analyse(back.photo(), &mut fake(&PAIR), MARGIN, &mut |_, _, _| true).unwrap();
    let e = back.evidence(&doubt);
    assert!(check(&e, MARGIN, Reliable, doubt.shield.clone()).is_err());
    let (_, kept) = check(&e, MARGIN, Uncertain, doubt.shield.clone()).unwrap();
    assert!(is_protected(&back, &kept, [0, 0, 1500, 1000]));
}

#[test]
fn zones_added_by_hand_join_the_others() {
    let scene = Scene::new(1500, 1000)
        .person(300, 100, 100)
        .with(BODY, [900, 100, 200, 700]);
    let out = run(&scene, &PAIR);
    let zone = Ellipse {
        center: [0.9, 0.8],
        radius: [0.05, 0.03],
        angle: 30.0,
    };
    let sure = confirmed(&out.shield, scene.size, &[zone], MARGIN).unwrap();
    assert!(sure.is_complete());
    assert_eq!(Shade::guard(&sure).at(0.9, 0.8), 1.0);
    assert!(
        sure.cells()
            .iter()
            .zip(out.shield.cells())
            .all(|(a, b)| a >= b)
    );
    assert!(is_protected(&scene, &sure, scene.faces()[0]));
    // La carte d'une autre photo ne se mélange pas.
    assert!(confirmed(&out.shield, (1000, 1500), &[], MARGIN).is_err());
}
