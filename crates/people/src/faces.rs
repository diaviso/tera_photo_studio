//! Détecteurs de visages : ce que chaque modèle reçoit, et comment lire ce qu'il rend.
//!
//! YuNet, BlazeFace ou les deux ensemble : le reste du programme ne voit que
//! [`FaceDetector`]. Les repères du visage (yeux, nez, bouche) ne sont jamais lus.

use tp_protocol::ai_worker::ModelRole;

use crate::found::Found;
use crate::picture::{Feed, Picture, Window};

/// Confiance à partir de laquelle une détection compte, et est protégée.
const SEEN: f64 = 0.3;
/// Confiance d'un visage net (ADR-12).
pub const CLEAR: f64 = 0.8;

/// Entrée ou sortie d'un modèle.
#[derive(Clone, Debug, PartialEq)]
pub struct Tensor {
    pub name: String,
    pub shape: Vec<usize>,
    pub values: Vec<f32>,
}

/// Sortie sans la forme ou les valeurs attendues : le modèle est en panne.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Abnormal;

pub trait FaceDetector: Sync {
    fn role(&self) -> ModelRole;
    /// Côté d'une fenêtre, et part commune à deux voisines, en pixels.
    fn window(&self) -> (u32, u32);
    /// Fenêtres confiées d'un coup au moteur, qui peut les mener de front.
    fn together(&self) -> usize;
    fn input(&self, photo: &Picture, from: Window) -> Tensor;
    /// Visages d'une fenêtre, en fractions de `photo`, doublons compris.
    fn read(
        &self,
        photo: (u32, u32),
        from: Window,
        outputs: &[Tensor],
    ) -> Result<Vec<Found>, Abnormal>;
}

/// Le détecteur d'un rôle ; `None` si ce rôle ne cherche pas de visages.
pub fn detector(role: ModelRole) -> Option<&'static dyn FaceDetector> {
    match role {
        ModelRole::FacesYunet => Some(&YuNet),
        ModelRole::FacesBlazeface => Some(&BlazeFace),
        ModelRole::Persons | ModelRole::HeadParts => None,
    }
}

/// Une sortie, contrôlée : bon nom, bonne forme, et que de vrais nombres.
pub(crate) fn output<'a>(
    outputs: &'a [Tensor],
    name: &str,
    shape: &[usize],
) -> Result<&'a [f32], Abnormal> {
    let found = outputs.iter().find(|t| t.name == name).ok_or(Abnormal)?;
    let sound = found.shape == shape
        && found.values.len() == shape.iter().product::<usize>()
        && found.values.iter().all(|v| v.is_finite());
    if sound {
        Ok(&found.values)
    } else {
        Err(Abnormal)
    }
}

/// Probabilité rendue par un modèle : de 0 à 1, à l'arrondi de calcul près.
pub(crate) fn share(v: f32) -> Result<f64, Abnormal> {
    if (-0.001..=1.001).contains(&v) {
        Ok(f64::from(v).clamp(0.0, 1.0))
    } else {
        Err(Abnormal)
    }
}

/// Zone de centre et de taille donnés, en pixels d'une fenêtre. Une zone insensée trahit une
/// panne : aucune détection ne se perd en silence.
pub(crate) fn placed(
    photo: (u32, u32),
    from: Window,
    [cx, cy, w, h]: [f64; 4],
    score: f64,
) -> Result<Found, Abnormal> {
    // Un visage ne dépasse guère de la fenêtre où il a été vu.
    let side = f64::from(from.width.max(from.height));
    let near = |v: f64| (-side..=2.0 * side).contains(&v);
    let sized = |v: f64| (0.5..=4.0 * side).contains(&v);
    if !(near(cx) && near(cy) && sized(w) && sized(h)) {
        return Err(Abnormal);
    }
    let (width, height) = (f64::from(photo.0), f64::from(photo.1));
    let x = (f64::from(from.x) + cx - w / 2.0) / width;
    let y = (f64::from(from.y) + cy - h / 2.0) / height;
    Found::new(x, y, w / width, h / height, score).ok_or(Abnormal)
}

/// YuNet : visages de 10 à 300 pixels environ. Entrée de taille libre, multiple de 32.
pub struct YuNet;

impl YuNet {
    const STRIDES: [u32; 3] = [8, 16, 32];

    fn padded(from: Window) -> (u32, u32) {
        let up = |n: u32| n.next_multiple_of(32);
        (up(from.width), up(from.height))
    }
}

impl FaceDetector for YuNet {
    fn role(&self) -> ModelRole {
        ModelRole::FacesYunet
    }

    fn window(&self) -> (u32, u32) {
        (640, 160)
    }

    fn together(&self) -> usize {
        1
    }

    fn input(&self, photo: &Picture, from: Window) -> Tensor {
        let (width, height) = Self::padded(from);
        let how = Feed {
            planes: true,
            bgr: true,
            signed: false,
            edge: 0,
        };
        Tensor {
            name: "input".into(),
            shape: vec![1, 3, height as usize, width as usize],
            values: photo.feed(from, width, height, how),
        }
    }

    fn read(
        &self,
        photo: (u32, u32),
        from: Window,
        outputs: &[Tensor],
    ) -> Result<Vec<Found>, Abnormal> {
        let (width, height) = Self::padded(from);
        let mut found = Vec::new();
        for stride in Self::STRIDES {
            let (columns, rows) = ((width / stride) as usize, (height / stride) as usize);
            let n = columns * rows;
            let class = output(outputs, &format!("cls_{stride}"), &[1, n, 1])?;
            let object = output(outputs, &format!("obj_{stride}"), &[1, n, 1])?;
            let boxes = output(outputs, &format!("bbox_{stride}"), &[1, n, 4])?;
            let stride = f64::from(stride);
            for (i, b) in boxes.as_chunks::<4>().0.iter().enumerate() {
                let score = (share(class[i])? * share(object[i])?).sqrt();
                if score < SEEN {
                    continue;
                }
                let place = |cell: usize, shift: f32| (cell as f64 + f64::from(shift)) * stride;
                let size = |v: f32| f64::from(v).exp() * stride;
                let zone = [
                    place(i % columns, b[0]),
                    place(i / columns, b[1]),
                    size(b[2]),
                    size(b[3]),
                ];
                found.push(placed(photo, from, zone, score)?);
            }
        }
        Ok(found)
    }
}

/// BlazeFace pleine portée : visages d'au moins 5 % de son entrée, fixe, de 192 pixels.
pub struct BlazeFace;

impl BlazeFace {
    const SIDE: u32 = 192;
    const CELLS: usize = 48;
    /// Sa zone va des sourcils au menton ; celle de YuNet, du front au menton.
    const LARGER: f64 = 1.25;
    /// Plus bas, il prend des mains et des plis de vêtement pour des visages.
    const SEEN: f64 = 0.4;
}

impl FaceDetector for BlazeFace {
    fn role(&self) -> ModelRole {
        ModelRole::FacesBlazeface
    }

    fn window(&self) -> (u32, u32) {
        (Self::SIDE, 64)
    }

    fn together(&self) -> usize {
        48
    }

    fn input(&self, photo: &Picture, from: Window) -> Tensor {
        let how = Feed {
            planes: false,
            bgr: false,
            signed: true,
            edge: 0,
        };
        let side = Self::SIDE as usize;
        Tensor {
            name: "image".into(),
            shape: vec![1, side, side, 3],
            values: photo.feed(from, Self::SIDE, Self::SIDE, how),
        }
    }

    fn read(
        &self,
        photo: (u32, u32),
        from: Window,
        outputs: &[Tensor],
    ) -> Result<Vec<Found>, Abnormal> {
        let n = Self::CELLS * Self::CELLS;
        let scores = output(outputs, "scores", &[1, n, 1])?;
        let boxes = output(outputs, "boxes", &[1, n, 16])?;
        let mut found = Vec::new();
        for (i, b) in boxes.as_chunks::<16>().0.iter().enumerate() {
            let score = 1.0 / (1.0 + (-f64::from(scores[i]).clamp(-100.0, 100.0)).exp());
            if score < Self::SEEN {
                continue;
            }
            let step = f64::from(Self::SIDE) / Self::CELLS as f64;
            let place = |cell: usize, shift: f32| (cell as f64 + 0.5) * step + f64::from(shift);
            let size = |v: f32| f64::from(v) * Self::LARGER;
            let zone = [
                place(i % Self::CELLS, b[0]),
                place(i / Self::CELLS, b[1]),
                size(b[2]),
                size(b[3]),
            ];
            found.push(placed(photo, from, zone, score)?);
        }
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tensor(name: &str, shape: &[usize], values: Vec<f32>) -> Tensor {
        Tensor {
            name: name.into(),
            shape: shape.to_vec(),
            values,
        }
    }

    /// Sorties de YuNet sans aucun visage.
    fn quiet(width: usize, height: usize) -> Vec<Tensor> {
        let mut out = Vec::new();
        for s in [8, 16, 32] {
            let n = width / s * (height / s);
            out.push(tensor(&format!("cls_{s}"), &[1, n, 1], vec![0.0; n]));
            out.push(tensor(&format!("obj_{s}"), &[1, n, 1], vec![0.0; n]));
            out.push(tensor(&format!("bbox_{s}"), &[1, n, 4], vec![0.0; n * 4]));
            // Présents dans le modèle, jamais lus : même abîmés, ils ne comptent pas.
            out.push(tensor(&format!("kps_{s}"), &[1, n, 10], vec![f32::NAN; n]));
        }
        out
    }

    fn values<'a>(outputs: &'a mut [Tensor], name: &str) -> &'a mut Vec<f32> {
        &mut outputs.iter_mut().find(|t| t.name == name).unwrap().values
    }

    const FROM: Window = Window {
        x: 480,
        y: 100,
        width: 630,
        height: 320,
    };
    const PHOTO: (u32, u32) = (1110, 740);

    #[test]
    fn yunet_boxes_land_where_the_sheet_says() {
        assert_eq!(YuNet::padded(FROM), (640, 320));
        let mut out = quiet(640, 320);
        assert_eq!(YuNet.read(PHOTO, FROM, &out), Ok(Vec::new()));
        // Pas de 16, colonne 7, ligne 3 : centre (7,25 ; 2,5) × 16, taille e^1 × 16 et 2 × 16.
        let i = 3 * 40 + 7;
        values(&mut out, "cls_16")[i] = 0.81;
        values(&mut out, "obj_16")[i] = 1.0;
        let shape = [0.25, -0.5, 1.0, 2.0f32.ln()];
        values(&mut out, "bbox_16")[i * 4..][..4].copy_from_slice(&shape);
        let found = YuNet.read(PHOTO, FROM, &out).unwrap();
        let (w, h) = (1f64.exp() * 16.0, 32.0);
        let (x, y) = (480.0 + 7.25 * 16.0 - w / 2.0, 100.0 + 2.5 * 16.0 - h / 2.0);
        let near = |a: f64, b: f64| assert!((a - b).abs() < 2e-6, "{a} et {b}");
        assert_eq!(found.len(), 1);
        near(found[0].x, x / 1110.0);
        near(found[0].y, y / 740.0);
        near(found[0].width, w / 1110.0);
        near(found[0].height, h / 740.0);
        assert!((0.8999..=0.9).contains(&found[0].score));
        // Sous le seuil : racine de 0,3 × 0,29.
        values(&mut out, "cls_16")[i] = 0.3;
        values(&mut out, "obj_16")[i] = 0.29;
        assert_eq!(YuNet.read(PHOTO, FROM, &out), Ok(Vec::new()));
    }

    #[test]
    fn blazeface_boxes_land_where_the_sheet_says() {
        let n = 48 * 48;
        let mut scores = vec![-20.0f32; n];
        let mut boxes = vec![0.0f32; n * 16];
        let i = 10 * 48 + 20;
        scores[i] = 3.0;
        boxes[i * 16..][..4].copy_from_slice(&[4.0, -6.0, 40.0, 48.0]);
        let out = [
            tensor("scores", &[1, n, 1], scores),
            tensor("boxes", &[1, n, 16], boxes),
        ];
        let from = Window {
            x: 128,
            y: 0,
            width: 192,
            height: 150,
        };
        let found = BlazeFace.read((400, 150), from, &out).unwrap();
        assert_eq!(found.len(), 1);
        let [cx, cy] = found[0].center();
        assert!((cx * 400.0 - (128.0 + 20.5 * 4.0 + 4.0)).abs() < 1e-3);
        assert!((cy * 150.0 - (10.5 * 4.0 - 6.0)).abs() < 1e-3);
        assert!((found[0].width * 400.0 - 50.0).abs() < 1e-3);
        assert!((found[0].height * 150.0 - 60.0).abs() < 1e-3);
        assert!((found[0].score - 0.9525).abs() < 1e-3);
    }

    /// Toute sortie douteuse arrête le détecteur ; jamais « aucun visage ».
    #[test]
    fn a_corrupted_output_is_a_failure_not_an_empty_photo() {
        let read = |change: &dyn Fn(&mut Vec<Tensor>)| {
            let mut out = quiet(640, 320);
            change(&mut out);
            YuNet.read(PHOTO, FROM, &out)
        };
        assert_eq!(read(&|_| ()), Ok(Vec::new()));
        for v in [f32::NAN, f32::INFINITY, -0.5, 1.5] {
            assert_eq!(read(&|o| values(o, "cls_8")[5] = v), Err(Abnormal));
            assert_eq!(read(&|o| values(o, "obj_32")[0] = v), Err(Abnormal));
        }
        assert_eq!(read(&|o| values(o, "bbox_8")[9] = f32::NAN), Err(Abnormal));
        assert_eq!(read(&|o| drop(o.remove(0))), Err(Abnormal));
        assert_eq!(read(&|o| o[0].shape = vec![1, 3200]), Err(Abnormal));
        assert_eq!(read(&|o| o[0].values.truncate(9)), Err(Abnormal));
        assert_eq!(read(&|o| *o = quiet(640, 352)), Err(Abnormal));
        // Un visage net, mais grand comme une ville, ou perdu très loin.
        for (k, v) in [(2, 9.0), (3, -9.0), (0, 500.0), (1, -500.0)] {
            let giant = |o: &mut Vec<Tensor>| {
                values(o, "cls_8")[0] = 0.9;
                values(o, "obj_8")[0] = 0.9;
                values(o, "bbox_8")[k] = v;
            };
            assert_eq!(read(&giant), Err(Abnormal));
        }
        let n = 48 * 48;
        let mut out = [
            tensor("scores", &[1, n, 1], vec![-9.0; n]),
            tensor("boxes", &[1, n, 16], vec![0.0; n * 16]),
        ];
        let from = Window {
            x: 0,
            y: 0,
            width: 192,
            height: 192,
        };
        let read = |o: &[Tensor]| BlazeFace.read((192, 192), from, o);
        assert_eq!(read(&out), Ok(Vec::new()));
        // Un visage sans surface.
        out[0].values[7] = 9.0;
        assert_eq!(read(&out), Err(Abnormal));
        out[0].values[7] = f32::NAN;
        assert_eq!(read(&out), Err(Abnormal));
    }

    #[test]
    fn each_role_has_its_own_reader() {
        for role in [ModelRole::FacesYunet, ModelRole::FacesBlazeface] {
            let d = detector(role).unwrap();
            assert_eq!(d.role(), role);
            let photo = Picture::new(700, 200, vec![9; 420_000]).unwrap();
            let from = Window {
                x: 100,
                y: 0,
                width: 150,
                height: 190,
            };
            let input = d.input(&photo, from);
            assert_eq!(input.values.len(), input.shape.iter().product::<usize>());
        }
        assert!(detector(ModelRole::Persons).is_none());
        assert!(detector(ModelRole::HeadParts).is_none());
    }
}
