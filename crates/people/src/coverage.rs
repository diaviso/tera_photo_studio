//! À quel point sait-on où sont les personnes ? Les quatre états de l'ADR-12.

use tp_protocol::ai_worker::{LoadState, ModelRole, ModelStatus};
use tp_protocol::common::CoverageState;

use crate::faces::{CLEAR, detector};
use crate::found::{Found, distinct};
use crate::persons;
use crate::picture::finest;

/// Visages d'une photo fiable, au plus.
pub const MAX_FACES: usize = 12;
/// Visages douteux d'une photo fiable, au plus. Ils sont protégés eux aussi.
pub const MAX_DOUBTFUL: usize = 3;
/// Au-dessous, en pixels de l'échelle la plus fine, un visage n'est jamais net.
const SMALLEST: f64 = 10.0;
/// Un visage est au moins cette part de sa personne. Plus petit, c'est celui d'un autre.
const FACE_SHARE: f64 = 0.05;
/// Deux visages nets qui se recouvrent autant ne comptent que pour une personne.
const SAME_HEAD: f64 = 0.4;
/// Ressemblance à partir de laquelle deux détections sont le même visage.
const SAME_FACE: f64 = 0.35;
/// Un visage douteux contenu à ce point dans un visage net n'en est qu'un morceau.
const PART_OF: f64 = 0.7;
/// Un écho n'est pas plus de trois fois plus grand ou plus petit que son visage.
const ECHO_SIZE: f64 = 3.0;
/// Grand côté sur petit côté : au-delà, la photo est trop déformée pour les détecteurs.
pub(crate) const MAX_RATIO: u32 = 8;

/// Ce que les détecteurs ont vu, et s'ils ont pu voir.
#[derive(Clone, Copy, Debug)]
pub struct Evidence<'a> {
    /// Taille de la photo analysée, en pixels.
    pub size: (u32, u32),
    /// Un par visage.
    pub faces: &'a [Found],
    /// Une par personne.
    pub persons: &'a [Found],
    /// Tous les modèles demandés, prêts ou non.
    pub models: &'a [ModelStatus],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Verdict {
    /// Jamais `Confirmed` : seul l'utilisateur confirme.
    pub state: CoverageState,
    /// Pourquoi la photo est incertaine, en clés de texte. Vide sinon.
    pub reasons: Vec<&'static str>,
    /// Personnes sans visage net : de dos, cachées, trop loin. Avec elles, celles dont le
    /// visage est peut-être le leur : on ne sait pas laquelle est de dos.
    pub faceless: Vec<Found>,
}

/// Visage net : assez sûr, et assez grand pour que cette confiance ait un sens.
pub fn is_clear(face: &Found, (width, height): (u32, u32)) -> bool {
    face.score >= CLEAR && short(face, (width, height)) >= SMALLEST
}

/// Plus petit côté, en pixels de l'échelle la plus fine.
pub(crate) fn short(f: &Found, (width, height): (u32, u32)) -> f64 {
    let scale = f64::from(finest(width, height));
    (f.width * f64::from(width)).min(f.height * f64::from(height)) * scale
}

/// Plus grand côté, en pixels.
fn long(f: &Found, (width, height): (u32, u32)) -> f64 {
    (f.width * f64::from(width)).max(f.height * f64::from(height))
}

/// Ce visage douteux est-il un visage net vu autrement ? Soit un morceau, coupé par le bord
/// d'une fenêtre ; soit un écho, vu à une échelle grossière et mal placé : le milieu de l'un
/// est encore dans l'autre.
fn repeats(doubtful: &Found, clear: &Found, size: (u32, u32)) -> bool {
    let ratio = long(doubtful, size) / long(clear, size);
    let near = doubtful.holds(clear.center()) || clear.holds(doubtful.center());
    doubtful.inside(clear) >= PART_OF || near && (1.0 / ECHO_SIZE..=ECHO_SIZE).contains(&ratio)
}

/// Visages distincts, à partir des détections de toutes les fenêtres. Un visage douteux qui
/// en répète un net ne compte pas : il reste seulement dans le masque.
pub fn counted(seen: &[Found], size: (u32, u32)) -> Vec<Found> {
    let clear: Vec<&Found> = seen.iter().filter(|f| is_clear(f, size)).collect();
    let mut out = distinct(seen, SAME_FACE);
    out.retain(|f| is_clear(f, size) || !clear.iter().any(|c| repeats(f, c, size)));
    out
}

/// Ce visage peut-il être celui de cette personne ?
fn belongs(face: &Found, person: &Found, size: (u32, u32)) -> bool {
    let [x, y] = face.center();
    let across = (x - person.x) / person.width;
    let down = (y - person.y) / person.height;
    (-0.1..=1.1).contains(&across)
        && (-0.15..=0.6).contains(&down)
        && long(face, size) >= FACE_SHARE * long(person, size)
}

/// Têtes distinctes, parmi les visages nets.
fn heads(clear: &[Found]) -> Vec<Found> {
    let mut out: Vec<Found> = Vec::new();
    for f in clear {
        let same = |h: &Found| f.inside(h) >= SAME_HEAD || h.inside(f) >= SAME_HEAD;
        if !out.iter().any(same) {
            out.push(*f);
        }
    }
    out
}

/// Personnes qui n'ont pas chacune leur propre visage net. Un visage ne sert qu'une fois :
/// devant une personne de dos, celui de son voisin ne rassure pas. Si deux personnes peuvent
/// prétendre au même, les deux sont rendues.
fn faceless(persons: &[Found], heads: &[Found], size: (u32, u32)) -> Vec<Found> {
    // Attribution qui sert le plus de personnes : chacune peut déplacer les précédentes.
    fn seat(
        person: usize,
        wants: &[Vec<usize>],
        tried: &mut [bool],
        owner: &mut [Option<usize>],
    ) -> bool {
        for &head in &wants[person] {
            if std::mem::replace(&mut tried[head], true) {
                continue;
            }
            if owner[head].is_none_or(|other| seat(other, wants, tried, owner)) {
                owner[head] = Some(person);
                return true;
            }
        }
        false
    }
    let wants: Vec<Vec<usize>> = persons
        .iter()
        .map(|p| {
            let own = |(i, h): (usize, &Found)| belongs(h, p, size).then_some(i);
            heads.iter().enumerate().filter_map(own).collect()
        })
        .collect();
    let mut owner = vec![None; heads.len()];
    let mut out = vec![false; persons.len()];
    for i in 0..persons.len() {
        let mut tried = vec![false; heads.len()];
        if !seat(i, &wants, &mut tried, &mut owner) {
            out[i] = true;
            // Chacun de ceux-là pourrait lui laisser son visage, et rester sans.
            for (rival, _) in owner.iter().zip(tried).filter(|(_, tried)| *tried) {
                out[rival.unwrap_or(i)] = true;
            }
        }
    }
    let all = persons.iter().zip(out);
    all.filter_map(|(p, out)| out.then_some(*p)).collect()
}

/// L'état de la photo. Toutes les raisons de douter sont rendues, pas seulement la première.
pub fn judge(e: &Evidence<'_>) -> Verdict {
    let mut reasons = Vec::new();
    let faces = |r: ModelRole| detector(r).is_some();
    let bodies = |r: ModelRole| r == persons::ROLE;
    let detectors: [(&dyn Fn(ModelRole) -> bool, _, _); 2] = [
        (
            &faces,
            "coverage.faces_unavailable",
            "coverage.faces_failed",
        ),
        (
            &bodies,
            "coverage.persons_unavailable",
            "coverage.persons_failed",
        ),
    ];
    for (wanted, unavailable, failed) in detectors {
        let states = || e.models.iter().filter(|m| wanted(m.role)).map(|m| m.state);
        let absent = |s| matches!(s, LoadState::Missing | LoadState::Refused);
        if states().next().is_none() || states().any(absent) {
            reasons.push(unavailable);
        }
        if states().any(|s| s == LoadState::Failed) {
            reasons.push(failed);
        }
    }
    let (long, short) = (e.size.0.max(e.size.1), e.size.0.min(e.size.1));
    if u64::from(long) > u64::from(short) * u64::from(MAX_RATIO) {
        reasons.push("coverage.extreme_shape");
    }
    let clear: Vec<Found> = e
        .faces
        .iter()
        .filter(|f| is_clear(f, e.size))
        .copied()
        .collect();
    let heads = heads(&clear);
    let faceless = faceless(e.persons, &heads, e.size);
    if !faceless.is_empty() {
        reasons.push("coverage.person_without_clear_face");
    }
    if !e.faces.is_empty() && clear.is_empty() {
        reasons.push("coverage.no_clear_face");
    }
    // Le détecteur prend parfois deux corps pour un, ou en manque un : à côté de quelqu'un, une
    // personne de dos passe alors inaperçue. Mesuré sur des groupes dessinés (ADR-12).
    if e.persons.len().max(heads.len()) > 1 {
        reasons.push("coverage.several_people");
    }
    if e.faces.len() > MAX_FACES {
        reasons.push("coverage.crowd");
    }
    if e.faces.len() - clear.len() > MAX_DOUBTFUL {
        reasons.push("coverage.many_doubtful_faces");
    }
    let state = if !reasons.is_empty() {
        CoverageState::Uncertain
    } else if e.faces.is_empty() {
        CoverageState::NoneFound
    } else {
        CoverageState::Reliable
    };
    Verdict {
        state,
        reasons,
        faceless,
    }
}

#[cfg(test)]
mod tests {
    use CoverageState::{NoneFound, Reliable, Uncertain};

    use super::*;

    const SIZE: (u32, u32) = (2000, 1500);
    const ALL: [ModelRole; 2] = [ModelRole::FacesYunet, ModelRole::Persons];

    fn face(x: f64, score: f64) -> Found {
        Found::new(x, 0.3, 0.05, 0.08, score).unwrap()
    }

    /// Debout, le visage en haut, à la même place que [`face`].
    fn person(x: f64) -> Found {
        Found::new(x - 0.05, 0.27, 0.15, 0.7, 0.9).unwrap()
    }

    fn verdict_of(models: &[ModelStatus], faces: &[Found], persons: &[Found]) -> Verdict {
        judge(&Evidence {
            size: SIZE,
            faces,
            persons,
            models,
        })
    }

    fn verdict(faces: &[Found], persons: &[Found]) -> Verdict {
        let state = LoadState::Ready;
        verdict_of(&ALL.map(|role| ModelStatus { role, state }), faces, persons)
    }

    /// Des gens bien séparés, et le visage de chacun.
    fn spaced(n: usize) -> (Vec<Found>, Vec<Found>) {
        let at = |i: usize| i as f64 * 0.2;
        (0..n).map(|i| (face(at(i), 0.9), person(at(i)))).unzip()
    }

    fn row(n: usize, score: f64) -> Vec<Found> {
        (0..n).map(|i| face(i as f64 * 0.06, score)).collect()
    }

    #[test]
    fn a_landscape_has_nobody_but_is_not_free() {
        let v = verdict(&[], &[]);
        assert_eq!((v.state, v.reasons.len()), (NoneFound, 0));
    }

    #[test]
    fn each_person_with_a_clear_face_is_reliable() {
        assert_eq!(verdict(&[face(0.3, 0.8)], &[person(0.3)]).state, Reliable);
        // Portrait serré : le détecteur de personnes ne voit pas toujours un buste.
        assert_eq!(verdict(&[face(0.3, 0.95)], &[]).state, Reliable);
    }

    #[test]
    fn a_face_just_under_the_threshold_is_not_clear() {
        let v = verdict(&[face(0.3, 0.7999)], &[person(0.3)]);
        assert_eq!(v.state, Uncertain);
        let both = [
            "coverage.person_without_clear_face",
            "coverage.no_clear_face",
        ];
        assert_eq!(v.reasons, both);
        let v = verdict(&[face(0.3, 0.31)], &[]);
        assert_eq!(
            (v.state, v.reasons),
            (Uncertain, vec!["coverage.no_clear_face"])
        );
    }

    #[test]
    fn a_person_seen_from_behind_makes_the_photo_uncertain() {
        let v = verdict(&[], &[person(0.3)]);
        assert_eq!(v.state, Uncertain);
        assert_eq!(v.reasons, ["coverage.person_without_clear_face"]);
        assert_eq!(v.faceless, [person(0.3)]);
        // Même à côté de quelqu'un de face.
        let v = verdict(&[face(0.3, 0.95)], &[person(0.3), person(0.6)]);
        assert_eq!((v.state, v.faceless), (Uncertain, vec![person(0.6)]));
        // Même enlacée avec quelqu'un de face : un visage ne rassure que pour une personne.
        // Comme on ne sait pas laquelle, les deux sont protégées.
        let v = verdict(&[face(0.3, 0.95)], &[person(0.3), person(0.32)]);
        assert_eq!((v.state, v.faceless.len()), (Uncertain, 2));
        // Même si un petit visage lointain apparaît par-dessus son épaule.
        let far = Found::new(0.32, 0.3, 0.01, 0.015, 0.95).unwrap();
        assert!(is_clear(&far, SIZE));
        assert_eq!(verdict(&[far], &[person(0.3)]).state, Uncertain);
        // Un même visage trouvé deux fois ne compte pas pour deux.
        let again = Found::new(0.31, 0.32, 0.03, 0.05, 0.85).unwrap();
        let v = verdict(&[face(0.3, 0.95), again], &[person(0.3), person(0.32)]);
        assert_eq!((v.state, v.faceless.len()), (Uncertain, 2));
    }

    /// À plusieurs, un corps peut en cacher un autre sans que rien ne le montre.
    #[test]
    fn several_people_are_uncertain() {
        const WHY: [&str; 1] = ["coverage.several_people"];
        let (faces, persons) = spaced(3);
        assert_eq!(verdict(&faces[..1], &persons[..1]).state, Reliable);
        for n in [2, 3] {
            let v = verdict(&faces[..n], &persons[..n]);
            assert_eq!((v.reasons, v.faceless.len()), (WHY.to_vec(), 0));
        }
        // Deux têtes comptent même si un corps a été manqué, ou si les deux n'en font qu'un.
        assert_eq!(verdict(&faces[..2], &persons[..1]).reasons, WHY);
        let wide = Found::new(0.0, 0.27, 0.4, 0.7, 0.9).unwrap();
        assert_eq!(verdict(&faces[..2], &[wide]).reasons, WHY);
    }

    /// Le premier servi peut céder sa place : l'ordre des détections ne crée aucun doute.
    #[test]
    fn faces_go_to_the_people_who_need_them() {
        let (a, b, c) = (face(0.30, 0.9), face(0.40, 0.9), face(0.50, 0.9));
        let wide = Found::new(0.25, 0.27, 0.35, 0.7, 0.9).unwrap();
        let people = [wide, person(0.30), person(0.50)];
        for turn in 0..3 {
            let mut people = people;
            people.rotate_left(turn);
            // Un groupe est incertain, mais personne n'est cru sans visage.
            assert!(verdict(&[a, b, c], &people).faceless.is_empty());
            assert!(verdict(&[c, b, a], &people).faceless.is_empty());
            // Deux visages pour trois : chacun des trois est peut-être celui de dos.
            let v = verdict(&[a, c], &people);
            assert_eq!((v.state, &v.faceless[..]), (Uncertain, &people[..]));
            // Celui de gauche a son visage à lui ; les deux autres se disputent le leur.
            let v = verdict(
                &[a, face(0.80, 0.9)],
                &[person(0.30), person(0.80), person(0.83)],
            );
            assert_eq!(v.faceless, [person(0.80), person(0.83)]);
        }
    }

    #[test]
    fn twelve_faces_at_most() {
        let crowd = |faces: &[Found]| verdict(faces, &[]).reasons.contains(&"coverage.crowd");
        assert!(!crowd(&row(12, 0.9)));
        assert!(crowd(&row(13, 0.9)));
        // Les visages douteux comptent dans la foule.
        let mixed = [row(11, 0.9), vec![face(0.8, 0.4), face(0.9, 0.4)]].concat();
        assert!(crowd(&mixed));
        assert!(!crowd(&mixed[..12]));
    }

    #[test]
    fn three_doubtful_faces_at_most() {
        let faces = [row(4, 0.5), vec![face(0.5, 0.9)]].concat();
        assert_eq!(verdict(&faces[1..], &[]).state, Reliable);
        let v = verdict(&faces, &[]);
        assert_eq!(v.reasons, ["coverage.many_doubtful_faces"]);
    }

    #[test]
    fn a_tiny_face_is_never_clear() {
        // Neuf pixels de large sur une photo de 2000, puis onze.
        let tiny = |w: f64| Found::new(0.3, 0.3, w / 2000.0, 12.0 / 1500.0, 0.99).unwrap();
        assert!(!is_clear(&tiny(9.0), SIZE) && is_clear(&tiny(11.0), SIZE));
        assert_eq!(verdict(&[tiny(9.0)], &[]).state, Uncertain);
        // Une petite photo est regardée agrandie : six pixels en deviennent douze.
        let six = Found::new(0.3, 0.3, 6.0 / 600.0, 6.0 / 400.0, 0.99).unwrap();
        assert!(is_clear(&six, (600, 400)) && !is_clear(&six, (300, 200)));
    }

    #[test]
    fn a_missing_or_broken_detector_is_always_uncertain() {
        let ready = |role| ModelStatus {
            role,
            state: LoadState::Ready,
        };
        let photos: [(&[Found], &[Found]); 2] = [(&[], &[]), (&[face(0.3, 0.95)], &[person(0.3)])];
        for (faces, persons) in photos {
            for state in [LoadState::Missing, LoadState::Refused, LoadState::Failed] {
                let failed = state == LoadState::Failed;
                for (role, name) in [(ALL[0], "faces"), (ALL[1], "persons")] {
                    let mut models = ALL.map(ready);
                    for m in models.iter_mut().filter(|m| m.role == role) {
                        m.state = state;
                    }
                    let v = verdict_of(&models, faces, persons);
                    let end = if failed { "failed" } else { "unavailable" };
                    assert_eq!(v.state, Uncertain);
                    assert_eq!(v.reasons, [format!("coverage.{name}_{end}")]);
                }
                // Deux détecteurs de visages demandés, un seul marche : le doute reste.
                let mut both = ALL.map(ready).to_vec();
                both.push(ModelStatus {
                    role: ModelRole::FacesBlazeface,
                    state,
                });
                assert_eq!(verdict_of(&both, faces, persons).state, Uncertain);
                // Les contours ne changent que le masque.
                let mut parts = ALL.map(ready).to_vec();
                parts.push(ModelStatus {
                    role: ModelRole::HeadParts,
                    state,
                });
                assert_ne!(verdict_of(&parts, faces, persons).state, Uncertain);
            }
            // Un détecteur jamais demandé manque autant qu'un détecteur absent.
            assert_eq!(verdict_of(&[], faces, persons).reasons.len(), 2);
            for role in ALL {
                assert_eq!(verdict_of(&[ready(role)], faces, persons).state, Uncertain);
            }
        }
    }

    #[test]
    fn a_ribbon_is_not_a_photo_the_detectors_know() {
        let models = ALL.map(|role| ModelStatus {
            role,
            state: LoadState::Ready,
        });
        for (size, state) in [
            ((4096, 512), NoneFound),
            ((4096, 511), Uncertain),
            ((511, 4096), Uncertain),
        ] {
            let v = judge(&Evidence {
                size,
                faces: &[],
                persons: &[],
                models: &models,
            });
            assert_eq!(v.state, state);
        }
    }

    #[test]
    fn a_piece_of_a_clear_face_is_not_another_face() {
        let whole = face(0.3, 0.95);
        let piece = Found::new(0.31, 0.32, 0.03, 0.03, 0.5).unwrap();
        let beside = Found::new(0.35, 0.32, 0.03, 0.03, 0.5).unwrap();
        assert_eq!(counted(&[whole, piece, beside], SIZE), [whole, beside]);
        // Un morceau net, ou dans un visage lui-même douteux, compte.
        let clear = Found {
            score: 0.9,
            ..piece
        };
        assert_eq!(counted(&[whole, clear], SIZE).len(), 2);
        assert_eq!(counted(&[face(0.3, 0.6), piece], SIZE).len(), 2);
        // Le même visage, un peu mieux noté mais mal placé, vu à une échelle grossière : les
        // morceaux se comparent à toutes les détections nettes, pas seulement à la gardée.
        let coarse = Found {
            y: whole.y + 0.03,
            score: 0.96,
            ..whole
        };
        let strip = Found::new(whole.x, whole.y, whole.width, 0.02, 0.5).unwrap();
        assert!(strip.inside(&coarse) < PART_OF);
        assert_eq!(counted(&[whole, coarse, strip], SIZE), [coarse]);
    }

    #[test]
    fn an_echo_of_a_clear_face_is_not_another_face() {
        // 100 × 120 pixels.
        let whole = face(0.3, 0.95);
        // Décalé d'un demi-visage et deux fois plus grand : vu à une échelle grossière.
        let echo = Found::new(0.28, 0.33, 0.09, 0.15, 0.4).unwrap();
        assert!(echo.likeness(&whole) < SAME_FACE && echo.inside(&whole) < PART_OF);
        assert_eq!(counted(&[whole, echo], SIZE), [whole]);
        // Un voisin qui dépasse derrière lui compte : son milieu est ailleurs.
        let neighbour = Found::new(0.345, 0.3, 0.05, 0.08, 0.4).unwrap();
        assert_eq!(counted(&[whole, neighbour], SIZE).len(), 2);
        // Un visage flou bien plus grand, tout près de l'appareil, compte aussi.
        let giant = Found::new(0.2, 0.1, 0.3, 0.5, 0.4).unwrap();
        assert_eq!(counted(&[whole, giant], SIZE).len(), 2);
        // Un écho net, ou l'écho d'un visage lui-même douteux, compte.
        let clear = Found { score: 0.9, ..echo };
        assert_eq!(counted(&[whole, clear], SIZE).len(), 2);
        assert_eq!(counted(&[face(0.3, 0.6), echo], SIZE).len(), 2);
    }

    /// Ajouter un doute n'améliore jamais l'état.
    #[test]
    fn more_doubt_never_frees_a_photo() {
        let cases = [
            (vec![], vec![]),
            (row(2, 0.9), vec![person(0.0)]),
            (row(12, 0.9), vec![]),
            (vec![face(0.4, 0.5)], vec![]),
            (row(3, 0.5), vec![person(0.6)]),
        ];
        for (faces, persons) in cases {
            let before = verdict(&faces, &persons).state;
            let more = [faces.clone(), vec![face(0.8, 0.5)]].concat();
            let after = [
                verdict(&more, &persons).state,
                verdict(&faces, &[persons.clone(), vec![person(0.8)]].concat()).state,
            ];
            for state in after {
                assert!(state == Uncertain || (before == Reliable && state == Reliable));
            }
        }
    }
}
