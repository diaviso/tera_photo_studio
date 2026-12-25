//! Une détection, et les doublons.

use std::cmp::Ordering;

use tp_protocol::ai_worker::FoundZone;

/// Visages ou personnes distincts gardés au plus. Très au-delà de la limite d'une photo
/// fiable : les suivants n'y changent rien, et le masque les compte tous.
const MOST: usize = 2000;

/// Visage ou personne, en fractions de la photo entière. Peut dépasser du cadre.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Found {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    /// Confiance, de 0 à 1.
    pub score: f64,
}

impl Found {
    /// Arrondie : relue d'un message, elle redonne exactement les mêmes calculs. `None`
    /// pour une zone impossible.
    pub fn new(x: f64, y: f64, width: f64, height: f64, score: f64) -> Option<Self> {
        let round = |v: f64| (v * 1e6).round() / 1e6;
        // Jamais arrondie au-dessus d'un seuil.
        let steps = (score * 1e4).floor();
        let above = (steps + 1.0) / 1e4;
        let out = Self {
            x: round(x),
            y: round(y),
            width: round(width).max(1e-6),
            height: round(height).max(1e-6),
            score: if above <= score { above } else { steps / 1e4 },
        };
        let place = [out.x, out.y].iter().all(|v| (-2.0..=3.0).contains(v));
        let size = [out.width, out.height].iter().all(|v| *v <= 4.0);
        let real = width > 0.0 && height > 0.0 && (0.0..=1.0).contains(&out.score);
        (place && size && real).then_some(out)
    }

    pub fn center(&self) -> [f64; 2] {
        [self.x + self.width / 2.0, self.y + self.height / 2.0]
    }

    /// Ce point est-il dans la zone ?
    pub fn holds(&self, [x, y]: [f64; 2]) -> bool {
        (self.x..=self.x + self.width).contains(&x) && (self.y..=self.y + self.height).contains(&y)
    }

    fn area(&self) -> f64 {
        self.width * self.height
    }

    fn common(&self, other: &Self) -> f64 {
        let side = |a: f64, u: f64, b: f64, v: f64| ((a + u).min(b + v) - a.max(b)).max(0.0);
        side(self.x, self.width, other.x, other.width)
            * side(self.y, self.height, other.y, other.height)
    }

    /// Surface commune sur surface totale.
    pub fn likeness(&self, other: &Self) -> f64 {
        let common = self.common(other);
        common / (self.area() + other.area() - common)
    }

    /// Part de cette zone contenue dans l'autre.
    pub fn inside(&self, other: &Self) -> f64 {
        self.common(other) / self.area()
    }

    /// La plus sûre d'abord ; à égalité, un ordre fixe.
    fn order(&self, other: &Self) -> Ordering {
        let place = |f: &Self| [f.x, f.y, f.width, f.height];
        let other_place = place(other);
        let mut places = place(self).into_iter().zip(other_place);
        other.score.total_cmp(&self.score).then_with(|| {
            places
                .try_fold(Ordering::Equal, first_difference)
                .unwrap_or_else(|o| o)
        })
    }
}

fn first_difference(_: Ordering, (a, b): (f64, f64)) -> Result<Ordering, Ordering> {
    match a.total_cmp(&b) {
        Ordering::Equal => Ok(Ordering::Equal),
        other => Err(other),
    }
}

/// Une détection par visage ou par personne : la plus sûre de chaque groupe. Ne dépend pas
/// de l'ordre d'arrivée.
pub fn distinct(found: &[Found], likeness: f64) -> Vec<Found> {
    let mut sorted = found.to_vec();
    sorted.sort_by(Found::order);
    let mut kept: Vec<Found> = Vec::new();
    for f in sorted {
        if kept.iter().all(|k| k.likeness(&f) < likeness) {
            kept.push(f);
        }
        if kept.len() == MOST {
            break;
        }
    }
    kept
}

impl From<&Found> for FoundZone {
    fn from(f: &Found) -> Self {
        Self {
            x: f.x,
            y: f.y,
            width: f.width,
            height: f.height,
            score: f.score,
        }
    }
}

impl From<&FoundZone> for Found {
    fn from(z: &FoundZone) -> Self {
        Self {
            x: z.x,
            y: z.y,
            width: z.width,
            height: z.height,
            score: z.score,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f64, y: f64, score: f64) -> Found {
        Found::new(x, y, 0.1, 0.2, score).unwrap()
    }

    #[test]
    fn an_impossible_zone_is_refused() {
        assert!(Found::new(0.1, 0.1, 0.1, 0.1, 0.5).is_some());
        assert!(Found::new(-0.1, 0.95, 0.3, 0.3, 1.0).is_some());
        for (x, w, score) in [
            (f64::NAN, 0.1, 0.5),
            (0.1, f64::INFINITY, 0.5),
            (0.1, 0.0, 0.5),
            (0.1, -1.0, 0.5),
            (9.0, 0.1, 0.5),
            (0.1, 0.1, f64::NAN),
            (0.1, 0.1, 1.2),
        ] {
            assert_eq!(Found::new(x, 0.1, w, 0.1, score), None);
        }
        // Un score presque suffisant ne le devient pas.
        assert!(at(0.1, 0.1, 0.799_999).score < 0.8);
        assert_eq!(at(0.1, 0.1, 0.8).score, 0.8);
    }

    #[test]
    fn a_zone_survives_a_message_bit_for_bit() {
        for i in 0..2000 {
            let v = f64::from(i) / 7.0 % 1.0;
            let f = Found::new(v - 0.3, 1.0 - v, v / 3.0 + 1e-7, v + 0.01, v).unwrap();
            assert_eq!(Found::from(&FoundZone::from(&f)), f);
            assert_eq!(Found::new(f.x, f.y, f.width, f.height, f.score), Some(f));
        }
    }

    #[test]
    fn duplicates_leave_the_surest_whatever_their_order() {
        let mut all = vec![
            at(0.1, 0.1, 0.7),
            at(0.105, 0.1, 0.9),
            at(0.11, 0.11, 0.9),
            at(0.5, 0.5, 0.4),
            at(0.5, 0.5, 0.4),
        ];
        let kept = distinct(&all, 0.35);
        assert_eq!(kept, [at(0.105, 0.1, 0.9), at(0.5, 0.5, 0.4)]);
        for _ in 0..all.len() {
            all.rotate_left(1);
            assert_eq!(distinct(&all, 0.35), kept);
        }
        // Deux visages côte à côte restent deux visages.
        assert_eq!(
            distinct(&[at(0.1, 0.1, 0.9), at(0.17, 0.1, 0.9)], 0.35).len(),
            2
        );
        let small = Found::new(0.12, 0.12, 0.05, 0.1, 0.5).unwrap();
        assert!((small.inside(&at(0.1, 0.1, 0.9)) - 1.0).abs() < 1e-9);
        assert!((at(0.1, 0.1, 0.9).inside(&small) - 0.25).abs() < 1e-9);
    }
}
