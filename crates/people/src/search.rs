//! Toute l'analyse d'une photo : fenêtres, modèles, décision, masque. Puis ce que le cœur en
//! contrôle, et ce que l'utilisateur confirme.

use rayon::prelude::*;
use tp_image_core::shield::Shield;
use tp_image_core::{Error, Result};
use tp_protocol::ai_worker::{LoadState, MAX_ZONES, ModelRole, ModelStatus};
use tp_protocol::common::CoverageState;
use tp_protocol::events::JobPhase;

use crate::again;
use crate::cover::{Ellipse, Zones, draw, least};
use crate::coverage::{Evidence, MAX_FACES, Verdict, counted, is_clear, judge, short};
use crate::faces::{Abnormal, FaceDetector, Tensor, detector};
use crate::found::Found;
use crate::outline::{self, Look, Outline};
use crate::persons;
use crate::picture::{Picture, Window, finest, windows};

/// Têtes dont on cherche le contour, les plus grandes d'abord. Au-delà, c'est une foule :
/// les suivantes gardent une enveloppe large.
const MOST_OUTLINES: usize = 16;

/// Visages douteux regardés une seconde fois, les plus sûrs d'abord. Les suivants comptent
/// sans autre examen.
const MOST_DOUBTS: usize = 128;

/// Ce qui exécute les modèles : le moteur isolé, ou un faux dans les essais.
pub trait Networks {
    /// Modèles demandés, prêts ou non.
    fn models(&self) -> Vec<ModelStatus>;
    /// Une exécution. `Err` : le modèle est en panne.
    fn run(&mut self, role: ModelRole, input: Tensor) -> Answer;
    /// Plusieurs exécutions d'un modèle : une réponse par demande, dans le même ordre.
    fn run_all(&mut self, role: ModelRole, inputs: Vec<Tensor>) -> Vec<Answer> {
        inputs.into_iter().map(|i| self.run(role, i)).collect()
    }
}

/// Sorties d'un modèle, par leur nom.
pub type Answer = std::result::Result<Vec<Tensor>, Abnormal>;

/// Empreinte du modèle pour lequel chaque lecture est écrite et essayée.
pub fn fingerprint(role: ModelRole) -> &'static str {
    match role {
        // YuNet, version de mai 2026.
        ModelRole::FacesYunet => "ebafce4e3c118d6554634be5c27ab333b4c047a9a8c3faf1d7cf93101c22f0f0",
        // BlazeFace pleine portée, converti par tools/models/convert.py.
        ModelRole::FacesBlazeface => {
            "c194fd330a1b369664c2036805b0a31b96ef7d3bea0ced45da52906cfc554d0c"
        }
        // YOLOX-S, version de novembre 2022.
        ModelRole::Persons => "c5c2d13e59ae883e6af3b45daea64af4833a4951c92d116ec270d9ddbe998063",
        // MediaPipe multiclasse, converti par tools/models/convert.py.
        ModelRole::HeadParts => "4183657e28e9b1226015e3a28386bffa510aa9aeb13afb7b726dd76f15451fe5",
    }
}

/// Sorties utiles d'un modèle, par leur nom. Les repères du visage que YuNet rend aussi n'y
/// sont pas : ils ne sortent jamais de la bibliothèque de calcul.
pub fn outputs(role: ModelRole) -> &'static [&'static str] {
    match role {
        ModelRole::FacesYunet => &[
            "cls_8", "cls_16", "cls_32", "obj_8", "obj_16", "obj_32", "bbox_8", "bbox_16",
            "bbox_32",
        ],
        ModelRole::FacesBlazeface => &["scores", "boxes"],
        ModelRole::Persons => &["output"],
        ModelRole::HeadParts => &["Identity"],
    }
}

/// Ce modèle répond-il, et de façon lisible ? Essayé sur une image grise, avant toute photo.
pub fn responds(role: ModelRole, networks: &mut dyn Networks) -> bool {
    let Ok(grey) = Picture::new(256, 256, vec![128; 256 * 256 * 3]) else {
        return false;
    };
    let (size, whole) = (grey.size(), grey.whole());
    let mut read = |input: Tensor, sound: &dyn Fn(&[Tensor]) -> bool| {
        networks.run(role, input).is_ok_and(|out| sound(&out))
    };
    if let Some(d) = detector(role) {
        let side = d.window().0.min(whole.width);
        let view = Window {
            width: side,
            height: side,
            ..whole
        };
        return read(d.input(&grey, view), &|out| d.read(size, view, out).is_ok());
    }
    if role == persons::ROLE {
        let input = persons::input(&grey, whole);
        return read(input, &|out| persons::read(size, whole, out).is_ok());
    }
    Found::new(0.25, 0.25, 0.5, 0.5, 1.0).is_some_and(|face| {
        let look = Look::new(face, size, 1.0);
        read(look.input(&grey), &|out| look.read(out).is_ok())
    })
}

/// Résultat d'une analyse. Éphémère : ni catalogue, ni journal.
pub struct Analysis {
    pub verdict: Verdict,
    pub faces: Vec<Found>,
    pub persons: Vec<Found>,
    /// État de chaque modèle après cette photo.
    pub models: Vec<ModelStatus>,
    /// Carte telle que calculée. Le cœur la complète, ou non, dans [`check`].
    pub shield: Shield,
}

/// Rend `true` pour continuer. Reçoit l'étape, ce qui est fait et le total.
pub type Tick<'a> = &'a mut dyn FnMut(JobPhase, u32, u32) -> bool;

struct Run<'a, 'b> {
    networks: &'a mut dyn Networks,
    models: Vec<ModelStatus>,
    tick: Tick<'b>,
    done: u32,
    total: u32,
}

impl Run<'_, '_> {
    fn is_ready(&self, role: ModelRole) -> bool {
        let ready = |m: &ModelStatus| m.role == role && m.state == LoadState::Ready;
        self.models.iter().any(ready)
    }

    fn step(&mut self, phase: JobPhase, count: usize) -> Result<()> {
        self.done += count as u32;
        if (self.tick)(phase, self.done.min(self.total), self.total) {
            Ok(())
        } else {
            Err(Error::Cancelled)
        }
    }

    /// Exécute un modèle et lit ses réponses, dans l'ordre des demandes. Une panne, une
    /// réponse insensée ou absente le retire pour cette photo ; ce qu'il a trouvé reste
    /// protégé.
    fn ask<T>(
        &mut self,
        role: ModelRole,
        inputs: Vec<Tensor>,
        read: impl Fn(usize, &[Tensor]) -> std::result::Result<T, Abnormal>,
    ) -> Vec<T> {
        let asked = inputs.len();
        let answers = self.networks.run_all(role, inputs).into_iter().enumerate();
        let read = |(i, answer): (usize, Answer)| answer.and_then(|out| read(i, &out)).ok();
        let out: Vec<T> = answers.take(asked).filter_map(read).collect();
        if out.len() < asked {
            for m in self.models.iter_mut().filter(|m| m.role == role) {
                m.state = LoadState::Failed;
            }
        }
        out
    }
}

/// Fenêtres d'un détecteur : (échelle, fenêtre). Il s'arrête à l'échelle où toute la photo
/// tient dans la moitié d'une fenêtre : un visage qui remplit la photo y reste lisible.
fn plan(d: &dyn FaceDetector, levels: &[Picture]) -> Vec<(usize, Window)> {
    let (side, shared) = d.window();
    let small = |p: &Picture| p.size().0.max(p.size().1) <= side / 2;
    let last = levels.iter().position(small).unwrap_or(levels.len());
    let places = |(i, p): (usize, &Picture)| {
        let (width, height) = p.size();
        windows(width, height, side, shared)
            .into_iter()
            .map(move |w| (i, w))
    };
    levels
        .iter()
        .enumerate()
        .take(last + 1)
        .flat_map(places)
        .collect()
}

/// Cherche les personnes d'une photo entière, redressée et non recadrée.
pub fn analyse(
    photo: Picture,
    networks: &mut dyn Networks,
    margin: f64,
    tick: Tick<'_>,
) -> Result<Analysis> {
    let size = photo.size();
    let levels = photo.levels();
    // La photo reçue suit parfois sa version agrandie.
    let photo = &levels[(finest(size.0, size.1) - 1) as usize];
    let mut run = Run {
        models: networks.models(),
        networks,
        tick,
        done: 0,
        total: 0,
    };

    let ready: Vec<&dyn FaceDetector> =
        run.models.iter().filter_map(|m| detector(m.role)).collect();
    let ready = ready.into_iter().filter(|d| run.is_ready(d.role()));
    let plans: Vec<_> = ready.map(|d| (d, plan(d, &levels))).collect();
    let views = if run.is_ready(persons::ROLE) {
        persons::views(size.0, size.1)
    } else {
        Vec::new()
    };
    run.total = (plans.iter().map(|(_, p)| p.len()).sum::<usize>() + views.len()) as u32;

    let mut seen: Vec<Found> = Vec::new();
    for (d, plan) in plans {
        for part in plan.chunks(d.together()) {
            if run.is_ready(d.role()) {
                let input = |(level, from): &(usize, Window)| d.input(&levels[*level], *from);
                let read = |i: usize, out: &[Tensor]| {
                    let (level, from) = part[i];
                    d.read(levels[level].size(), from, out)
                };
                let inputs = part.par_iter().map(input).collect();
                seen.extend(run.ask(d.role(), inputs, read).into_iter().flatten());
            }
            run.step(JobPhase::Process, part.len())?;
        }
    }
    let mut people: Vec<(Window, Found)> = Vec::new();
    for view in views {
        if run.is_ready(persons::ROLE) {
            let read = |_, out: &[Tensor]| persons::read(size, view, out);
            let inputs = vec![persons::input(photo, view)];
            let found = run.ask(persons::ROLE, inputs, read);
            people.extend(found.into_iter().flatten().map(|f| (view, f)));
        }
        run.step(JobPhase::Process, 1)?;
    }

    let mut faces = counted(&seen, size);
    let mut people = persons::gathered(&people, size);
    faces.truncate(MAX_ZONES);
    people.truncate(MAX_ZONES);
    // Une foule reste une foule, quoi que deviennent ses visages douteux.
    if faces.iter().filter(|f| is_clear(f, size)).count() <= MAX_FACES {
        look_again(&mut run, photo, &mut faces)?;
    }
    let verdict = judge(&Evidence {
        size,
        faces: &faces,
        persons: &people,
        models: &run.models,
    });

    let outlines = outlines(&mut run, photo, &faces)?;
    let zones = Zones {
        faces: &seen,
        outlines: &outlines,
        faceless: &verdict.faceless,
        added: &[],
    };
    Ok(Analysis {
        faces,
        persons: people,
        models: run.models,
        shield: draw(size, &zones, margin)?,
        verdict,
    })
}

/// Retire du compte les visages douteux qu'aucun détecteur ne revoit de près et redressés.
/// Ils restent dans le masque. Une panne pendant ce regard ne retire rien.
fn look_again(run: &mut Run<'_, '_>, photo: &Picture, faces: &mut Vec<Found>) -> Result<()> {
    let size = photo.size();
    let mut left = MOST_DOUBTS;
    let mut kept = Vec::new();
    for face in faces.iter() {
        if is_clear(face, size) || left == 0 {
            kept.push(*face);
            continue;
        }
        left -= 1;
        let roles: Vec<ModelRole> = run.models.iter().map(|m| m.role).collect();
        let mut seen = false;
        for d in roles.into_iter().filter_map(detector) {
            if !seen {
                let read = |i: usize, out: &[Tensor]| again::read(d, i, out);
                let inputs = again::inputs(d, photo, face);
                let views = run.ask(d.role(), inputs, read);
                seen = !run.is_ready(d.role()) || again::holds(face, short(face, size), &views);
            }
        }
        if seen {
            kept.push(*face);
        }
        run.step(JobPhase::Process, 0)?;
    }
    *faces = kept;
    Ok(())
}

/// Contours des plus grandes têtes. Ceux qui manquent laissent une enveloppe large.
fn outlines(run: &mut Run<'_, '_>, photo: &Picture, faces: &[Found]) -> Result<Vec<Outline>> {
    let size = photo.size();
    let tall = |f: &Found| f.height * f64::from(size.1);
    let mut heads: Vec<&Found> = faces
        .iter()
        .filter(|f| tall(f) >= outline::SMALLEST)
        .collect();
    heads.sort_by(|a, b| tall(b).total_cmp(&tall(a)));
    heads.truncate(MOST_OUTLINES);
    if !run.is_ready(outline::ROLE) {
        heads.clear();
    }
    // Le masque lui-même est la dernière étape.
    (run.done, run.total) = (0, heads.len() as u32 + 1);
    let mut out = Vec::new();
    for face in heads {
        for zoom in outline::ZOOMS {
            if !run.is_ready(outline::ROLE) {
                break;
            }
            let look = Look::new(*face, size, zoom);
            let inputs = vec![look.input(photo)];
            let mut answers = run.ask(outline::ROLE, inputs, |_, out| look.read(out));
            let Some((Some(found), cut)) = answers.pop() else {
                break;
            };
            out.push(found);
            if !cut {
                break;
            }
        }
        run.step(JobPhase::Compose, 1)?;
    }
    run.step(JobPhase::Compose, 1)?;
    Ok(out)
}

/// Contrôle du cœur, qui ne croit pas le moteur : l'état annoncé est refait à partir des
/// zones, et la carte couvre au moins chaque tête annoncée, marge comprise.
///
/// Rend la décision et la carte à garder : complète, donc suffisante, seulement si la photo
/// est `Reliable`. Sinon elle protège toute la photo jusqu'à [`confirmed`] ou [`nobody`].
pub fn check(
    evidence: &Evidence<'_>,
    margin: f64,
    state: CoverageState,
    shield: Shield,
) -> Result<(Verdict, Shield)> {
    let verdict = judge(evidence);
    if verdict.state != state {
        return Err(Error::Invalid("état contredit par les zones"));
    }
    if shield.is_complete() {
        return Err(Error::Invalid("carte complétée par le moteur"));
    }
    let least = least(evidence.size, evidence.faces, &verdict.faceless, margin)?;
    let covered = least.size() == shield.size()
        && shield
            .cells()
            .iter()
            .zip(least.cells())
            .all(|(a, b)| a >= b);
    if !covered {
        return Err(Error::Invalid("carte plus petite que les têtes"));
    }
    let reliable = state == CoverageState::Reliable;
    let shield = if reliable { shield.completed() } else { shield };
    Ok((verdict, shield))
}

/// Zones confirmées par l'utilisateur : celles que le moteur a trouvées, toujours gardées, et
/// celles qu'il ajoute. L'état devient `Confirmed`.
pub fn confirmed(
    found: &Shield,
    size: (u32, u32),
    added: &[Ellipse],
    margin: f64,
) -> Result<Shield> {
    let zones = Zones {
        added,
        ..Zones::default()
    };
    let mut out = draw(size, &zones, margin)?;
    out.join(found)?;
    Ok(out.completed())
}

/// Masque d'une photo où l'utilisateur confirme qu'il n'y a personne. Refusé dès qu'un
/// détecteur a vu quelqu'un : il reste alors à confirmer les zones.
pub fn nobody(evidence: &Evidence<'_>) -> Result<Shield> {
    if evidence.faces.is_empty() && evidence.persons.is_empty() {
        Ok(draw(evidence.size, &Zones::default(), 0.0)?.completed())
    } else {
        Err(Error::Invalid("quelqu'un a été vu sur cette photo"))
    }
}
