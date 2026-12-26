//! Provenance d'un résultat (docs 05 et 19) : ce qui lui a été fait, et par quoi.
//!
//! Tirée de ce que le catalogue a noté au moment du calcul. Rien n'y désigne la photo, son
//! propriétaire ou son ordinateur, et rien n'y dit où se trouve une personne.

use rusqlite::{Connection, OptionalExtension};
use serde_json::Value;
use tp_image_core::geometry::Geometry;
use tp_protocol::adjustments::{Adjustments, Curve};
use tp_protocol::common::OperationClass::{A, B, C, D, E};
use tp_protocol::common::*;
use tp_protocol::identity::{GuardMeasure, ProtectedZone};
use tp_protocol::provenance::*;

use crate::Inner;
use crate::db::{Word, word};
use crate::enhance::Noted;
use crate::fault::{Fault, Result};
use crate::policy::key;
use crate::time::text;

/// Classe de chaque réglage (doc 19) ; `None` : cadrage, commun à toute l'image. Un réglage
/// oublié ici fait refuser le rapport : mieux vaut aucun rapport qu'un rapport incomplet.
const CLASSES: &[(&str, Option<OperationClass>)] = &[
    ("exposure_ev", Some(A)),
    ("auto_exposure_max_ev", Some(A)),
    ("temperature_kelvin", Some(A)),
    ("temperature_shift", Some(A)),
    ("tint", Some(A)),
    ("contrast", Some(A)),
    ("highlights", Some(A)),
    ("shadows", Some(A)),
    ("whites", Some(A)),
    ("blacks", Some(A)),
    ("saturation", Some(A)),
    ("vibrance", Some(A)),
    ("curve_luma", Some(A)),
    ("curve_red", Some(A)),
    ("curve_green", Some(A)),
    ("curve_blue", Some(A)),
    ("hsl", Some(A)),
    ("split_tone", Some(A)),
    ("monochrome", Some(A)),
    ("lut", Some(A)),
    ("vignette", Some(A)),
    ("masks", Some(A)),
    ("repairs", Some(E)),
    ("sharpen_amount", Some(B)),
    ("sharpen_radius_px", Some(B)),
    ("sharpen_threshold", Some(B)),
    ("denoise_luma", Some(B)),
    ("denoise_chroma", Some(B)),
    ("moire", Some(B)),
    ("deblock", Some(B)),
    ("deblur", Some(B)),
    ("local_contrast", Some(B)),
    ("dehaze", Some(B)),
    ("grain", Some(B)),
    ("hot_pixels", Some(B)),
    ("chromatic_aberration", Some(B)),
    ("crop", None),
    ("rotation_deg", None),
    ("flip_horizontal", None),
    ("perspective", None),
];

fn class(name: &str) -> Result<Option<OperationClass>> {
    let known = CLASSES.iter().find(|c| c.0 == name);
    known
        .map(|c| c.1)
        .ok_or(Fault::new(ErrorCode::Internal, "errors.catalog"))
}

fn operation(key: MessageKey, class: Option<OperationClass>) -> ProvenanceOperation {
    ProvenanceOperation {
        key,
        class,
        zone: None,
        value: None,
        on_people: None,
        curve: None,
        table_sha256: None,
    }
}

/// Nombres et marches d'un réglage, avec leur chemin. Zéro ne change rien : il ne se dit pas.
fn values(at: &str, value: &Value, found: &mut dyn FnMut(&str, Option<f64>)) {
    match value {
        Value::Object(fields) => {
            for (name, v) in fields {
                values(&format!("{at}.{name}"), v, found);
            }
        }
        Value::Number(n) => {
            if let Some(v) = n.as_f64().filter(|v| *v != 0.0) {
                found(at, Some(v));
            }
        }
        Value::Bool(true) => found(at, None),
        _ => {}
    }
}

/// Zones dessinées à la main : leurs réglages et leur rang, jamais leur place.
fn zones(
    whole: &Adjustments,
    people: Option<&Adjustments>,
    out: &mut Vec<ProvenanceOperation>,
) -> Result<()> {
    let masks = whole.masks.iter().flat_map(|m| &m.0).enumerate();
    for (rank, mask) in masks.filter(|(_, m)| !m.disabled) {
        let held = people.map(|p| p.masks.as_ref().and_then(|m| m.0.get(rank)));
        let held = held.map(|m| serde_json::to_value(m.map(|m| m.adjustments)));
        let held = held.transpose()?;
        let asked = serde_json::to_value(mask.adjustments)?;
        let class = class("masks")?;
        if mask.fill.is_some() {
            out.push(ProvenanceOperation {
                zone: Some(rank as u32 + 1),
                ..operation(key("masks.fill"), Some(E))
            });
        }
        values("masks", &asked, &mut |path, value| {
            let name = path.trim_start_matches("masks.");
            let kept = |h: &Value| h.get(name).and_then(Value::as_f64).unwrap_or(0.0);
            out.push(ProvenanceOperation {
                zone: Some(rank as u32 + 1),
                value,
                on_people: held.as_ref().map(kept).filter(|h| Some(*h) != value),
                ..operation(key(path), class)
            });
        });
    }
    Ok(())
}

/// Opérations d'une recette, et ce que les personnes ont reçu à la place.
fn operations(
    whole: &Adjustments,
    people: Option<&Adjustments>,
    table: Option<&str>,
) -> Result<Vec<ProvenanceOperation>> {
    let Value::Object(fields) = serde_json::to_value(whole)? else {
        return Err(Fault::new(ErrorCode::Internal, "errors.catalog"));
    };
    let mut out = Vec::new();
    for (name, value) in &fields {
        let class = class(name)?;
        let amount = value.get("amount").and_then(Value::as_f64);
        match name.as_str() {
            "masks" => zones(whole, people, &mut out)?,
            // Leur nombre, jamais leur place.
            "repairs" => {
                let made = whole.repairs.iter().flat_map(|r| &r.0);
                let made = made.filter(|r| !r.disabled && r.opacity.0 > 0.0).count();
                if made > 0 {
                    out.push(ProvenanceOperation {
                        value: Some(made as f64),
                        ..operation(key(name), class)
                    });
                }
            }
            // La graine du grain ne dit rien ; la table se reconnaît à son empreinte.
            "grain" | "lut" => {
                if amount.is_some_and(|v| v != 0.0) {
                    let used = table.filter(|_| name == "lut");
                    out.push(ProvenanceOperation {
                        value: amount,
                        table_sha256: used.map(|t| Sha256Hex(t.into())),
                        ..operation(key(name), class)
                    });
                }
            }
            _ if name.starts_with("curve_") => out.push(ProvenanceOperation {
                curve: Some(serde_json::from_value::<Curve>(value.clone())?),
                ..operation(key(name), class)
            }),
            _ => {
                let held = people.map(|p| match name.as_str() {
                    "sharpen_amount" => p.sharpen_amount.map_or(0.0, |v| v.0),
                    "deblur" => p.deblur.map_or(0.0, |v| v.0),
                    // Le reste vaut pour toute la photo.
                    _ => f64::NAN,
                });
                let held = held.filter(|h| h.is_finite());
                values(name, value, &mut |path, value| {
                    out.push(ProvenanceOperation {
                        value,
                        on_people: held.filter(|h| Some(*h) != value),
                        ..operation(key(path), class)
                    });
                });
            }
        }
    }
    out.sort_by(|a, b| (&a.key.0, a.zone).cmp(&(&b.key.0, b.zone)));
    Ok(out)
}

/// Phrase pour qui lit le fichier sans l'application. Elle ne dit que ce qui est sûr.
/// `learnt` : nom du modèle, et vrai s'il est resté hors des personnes.
fn statement(
    operations: &[ProvenanceOperation],
    learnt: Option<(&str, bool)>,
) -> ProvenanceStatement {
    let has = |k: &str| operations.iter().any(|o| o.key.0 == k);
    if let Some((name, around)) = learnt {
        let (fr, en) = if around {
            (
                "Les personnes viennent du seul calcul classique, sans intelligence \
                 artificielle.",
                "The people come from classic processing only, without artificial intelligence.",
            )
        } else {
            (
                "Personne n'a été signalé sur cette photo.",
                "Nobody was reported in this photo.",
            )
        };
        let place = |a, b| if around { a } else { b };
        return ProvenanceStatement {
            fr: DisplayText(format!(
                "Un modèle d'intelligence artificielle ({name}) a ajouté du détail {}. Ce \
                 détail est plausible, pas certain\u{a0}: il a pu être inventé. {fr}",
                place("autour des personnes", "à toute l'image")
            )),
            en: DisplayText(format!(
                "An artificial intelligence model ({name}) added detail {}. This detail is \
                 plausible, not certain: it may be invented. {en}",
                place("around the people", "to the whole image")
            )),
        };
    }
    let (mut fr, mut en) = if has("recipe.grain") {
        (
            "Calcul classique, sans intelligence artificielle. Un grain artificiel, uniforme, \
             a été ajouté\u{a0}; aucun autre détail n'a été inventé."
                .to_owned(),
            "Classic processing, without artificial intelligence. An even, artificial grain \
             was added; no other detail was invented."
                .to_owned(),
        )
    } else {
        (
            "Calcul classique, sans intelligence artificielle\u{a0}: aucun détail n'a été inventé."
                .to_owned(),
            "Classic processing, without artificial intelligence: no detail was invented."
                .to_owned(),
        )
    };
    if has("provenance.enlarged") {
        fr.push_str(" L'agrandissement ne fait pas apparaître de détail absent de la photo.");
        en.push_str(" Enlarging does not bring out detail that is missing from the photo.");
    }
    ProvenanceStatement {
        fr: DisplayText(fr),
        en: DisplayText(en),
    }
}

/// Ce que le catalogue a noté d'un résultat.
struct Made {
    recipe: String,
    people: Option<String>,
    engine: Option<String>,
    size: PixelSize,
    original: PixelSize,
    raw: bool,
    at: i64,
}

fn made(db: &Connection, id: ArtifactId) -> Result<Made> {
    let sql = "SELECT r.recipe_json, a.people_json, a.engine, a.width, a.height, p.width, p.height,
          p.media_type = 'image/x-raw', a.created_at
        FROM artifacts a JOIN assets p ON p.id = a.asset_id JOIN revisions r ON r.id = a.revision_id
        WHERE a.id = ?1 AND a.kind = 'master'";
    let row = db.query_row(sql, [word(&id)], |r| {
        Ok(Made {
            recipe: r.get(0)?,
            people: r.get(1)?,
            engine: r.get(2)?,
            size: PixelSize {
                width: r.get(3)?,
                height: r.get(4)?,
            },
            original: PixelSize {
                width: r.get(5)?,
                height: r.get(6)?,
            },
            raw: r.get(7)?,
            at: r.get(8)?,
        })
    });
    row.optional()?
        .ok_or(Fault::missing("errors.result_unknown"))
}

fn table_of(db: &Connection, a: &Adjustments) -> Result<Option<String>> {
    let Some(used) = &a.lut else { return Ok(None) };
    let sql = "SELECT sha256 FROM profiles WHERE id = ?1";
    let found = db.query_row(sql, [word(&used.profile_id)], |r| r.get(0));
    Ok(found.optional()?)
}

impl Inner {
    /// Un résultat, ou un fichier sorti : le même rapport, avec ce que le fichier y ajoute.
    pub fn provenance(&self, r: &ProvenanceGetRequest) -> Result<ProvenanceReport> {
        self.db(|db| match (r.artifact_id, r.export_id) {
            (Some(artifact), _) => self.made_report(db, artifact, None),
            (None, Some(export)) => {
                let sql = "SELECT 1 FROM exports WHERE id = ?1 AND state = 'published'";
                if !db.prepare(sql)?.exists([word(&export)])? {
                    return Err(Fault::missing("errors.export_unknown"));
                }
                self.file_report(db, export)
            }
            (None, None) => Err(Fault::invalid("errors.invalid_request")),
        })
    }

    /// Rapport d'un fichier contrôlé, sorti ou sur le point de sortir.
    pub fn file_report(&self, db: &Connection, id: ExportId) -> Result<ProvenanceReport> {
        let sql = "SELECT e.artifact_id, e.rendition, e.sha256, g.verdict, e.width, e.height
                   FROM exports e JOIN guards g ON g.id = e.guard_id
                   WHERE e.id = ?1 AND e.sha256 IS NOT NULL";
        let row = db.query_row(sql, [word(&id)], |r| {
            let artifact: ArtifactId = r.get::<_, Word<_>>(0)?.0;
            let verdict: GuardVerdict = r.get::<_, Word<_>>(3)?.0;
            let (width, height) = (r.get(4)?, r.get(5)?);
            let size = PixelSize { width, height };
            Ok((artifact, r.get::<_, String>(1)?, r.get(2)?, verdict, size))
        });
        let (artifact, rendition, sha256, verdict, size) = row
            .optional()?
            .ok_or(Fault::missing("errors.export_unknown"))?;
        let made: RenditionSpec = serde_json::from_str(&rendition)?;
        let file = ProvenanceFile {
            sha256: Sha256Hex(sha256),
            format: made.format,
            bit_depth: made.bit_depth,
            quality: made.quality,
            color: made.color,
            size,
            frame: match made.dimension {
                Some(DimensionSpec::Box { fit, .. }) if fit != Fit::Contain => Some(fit),
                _ => None,
            },
            watermark: made.watermark_id.is_some(),
            verdict,
        };
        self.made_report(db, artifact, Some(file))
    }

    fn made_report(
        &self,
        db: &Connection,
        id: ArtifactId,
        file: Option<ProvenanceFile>,
    ) -> Result<ProvenanceReport> {
        let made = made(db, id)?;
        let whole: Adjustments = serde_json::from_str(&made.recipe)?;
        let people: Option<Adjustments> =
            made.people.map(|p| serde_json::from_str(&p)).transpose()?;
        let table = table_of(db, &whole)?;
        let mut list = operations(&whole, people.as_ref(), table.as_deref())?;
        if made.raw {
            // Dématriçage du RAW, avant tout réglage.
            let first = operation(MessageKey("provenance.raw_developed".into()), Some(B));
            list.insert(0, first);
        }
        let from = Geometry::new(&whole, made.original.width, made.original.height)?.size();
        if from != made.size {
            let ratio = f64::from(made.size.width) / f64::from(from.width);
            let key = if made.size.width < from.width || made.size.height < from.height {
                "provenance.reduced"
            } else {
                "provenance.enlarged"
            };
            list.push(ProvenanceOperation {
                value: Some((ratio * 1e4).round() / 1e4),
                ..operation(MessageKey(key.into()), Some(B))
            });
        }
        let noted = made.engine.as_deref().and_then(Noted::read);
        let noted = noted.unwrap_or_default();
        if let Some(l) = &noted.learnt {
            list.push(ProvenanceOperation {
                value: Some((l.alpha.0 * 1e4).round() / 1e4),
                ..operation(MessageKey("provenance.enhanced".into()), Some(l.class))
            });
        }
        let guard = self.guard(db, id)?;
        let around = guard.zone != ProtectedZone::Nobody;
        let named = noted.learnt.as_ref().map(|l| match &l.service {
            Some(s) => format!("{}, {}", l.name.0, s.name.0),
            None => l.name.0.clone(),
        });
        let named = named.as_deref().map(|name| (name, around));
        let statement = statement(&list, named);
        let learnt = |o: &ProvenanceOperation| matches!(o.class, Some(C | D | E));
        Ok(ProvenanceReport {
            format: ProvenanceFormat,
            schema_version: SchemaV1,
            application: DisplayText(format!("TeraPhoto Studio {}", self.config.version)),
            created_at: text(made.at),
            original_size: made.original,
            final_size: made.size,
            engine: noted.engine,
            guard: ProvenanceGuard {
                policy_version: guard.policy_version,
                identity_mode: guard.identity_mode,
                coverage: guard.coverage,
                zone: guard.zone,
                verdict: guard.verdict,
                action: guard.action,
                reason_keys: guard.reason_keys,
                // Le rapport peut être donné à quelqu'un : il ne dit pas où est la personne.
                measures: guard
                    .measures
                    .into_iter()
                    .map(|m| GuardMeasure { at: None, ..m })
                    .collect(),
                review: guard.review,
                checked_at: guard.checked_at,
            },
            invented_details: list.iter().any(learnt),
            statement,
            learnt: noted.learnt,
            classic_because: noted.because,
            operations: list,
            file,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn of(v: Value) -> Adjustments {
        serde_json::from_value(v).unwrap()
    }

    #[test]
    fn every_setting_has_a_class() {
        let schema = serde_json::to_value(schemars::schema_for!(Adjustments)).unwrap();
        let fields = schema["properties"].as_object().unwrap();
        for name in fields.keys() {
            assert!(class(name).is_ok(), "{name} n'a pas de classe");
        }
        assert_eq!(fields.len(), CLASSES.len());
        assert_eq!(
            class("teleport").unwrap_err().code,
            ErrorCode::Internal,
            "un réglage inconnu fait refuser le rapport"
        );
    }

    #[test]
    fn a_report_says_values_and_never_places() {
        let zone = |ev: f64, disabled: bool| {
            json!({"shape": {"kind": "radial", "center": [0.4321, 0.8765], "radius_x": 0.1,
                "radius_y": 0.2, "angle": 0, "feather": 0.5}, "invert": false,
                "disabled": disabled, "adjustments": {"exposure_ev": ev, "tint": 0}})
        };
        let table = "00000000-0000-4000-8000-00000000000f";
        let whole = of(json!({
            "exposure_ev": 0.5, "hsl": {"red": {"hue": 4, "saturation": 0}},
            "curve_luma": [[0, 0], [1, 0.9]], "hot_pixels": true,
            "monochrome": {"red": 0.3, "green": 0.6, "blue": 0.1},
            "lut": {"profile_id": table, "amount": 0.5}, "grain": {"amount": 0.2, "seed": 77},
            "sharpen_amount": 0.2, "sharpen_radius_px": 1.5, "deblur": 0.1,
            "crop": {"x": 0, "y": 0.25, "width": 1, "height": 0.5},
            "masks": [zone(1.0, false), zone(2.0, true), zone(0.25, false)]
        }));
        let people = of(json!({"sharpen_amount": 0.15, "sharpen_radius_px": 1.5,
            "masks": [zone(0.5, false), zone(2.0, true), zone(0.25, false)]}));
        let list = operations(&whole, Some(&people), Some("ab")).unwrap();
        let line = |o: &ProvenanceOperation| {
            let name = o.key.0.trim_start_matches("recipe.").to_owned();
            (name, o.zone, o.value, o.on_people)
        };
        let lines: Vec<_> = list.iter().map(line).collect();
        let row = |name: &str, zone, value, people| (name.to_owned(), zone, value, people);
        assert_eq!(
            lines,
            [
                row("crop.height", None, Some(0.5), None),
                row("crop.width", None, Some(1.0), None),
                row("crop.y", None, Some(0.25), None),
                row("curve_luma", None, None, None),
                row("deblur", None, Some(0.1), Some(0.0)),
                row("exposure_ev", None, Some(0.5), None),
                row("grain", None, Some(0.2), None),
                row("hot_pixels", None, None, None),
                row("hsl.red.hue", None, Some(4.0), None),
                row("lut", None, Some(0.5), None),
                row("masks.exposure_ev", Some(1), Some(1.0), Some(0.5)),
                row("masks.exposure_ev", Some(3), Some(0.25), None),
                row("monochrome.blue", None, Some(0.1), None),
                row("monochrome.green", None, Some(0.6), None),
                row("monochrome.red", None, Some(0.3), None),
                row("sharpen_amount", None, Some(0.2), Some(0.15)),
                row("sharpen_radius_px", None, Some(1.5), None),
            ]
        );
        assert_eq!(list[9].table_sha256.as_ref().unwrap().0, "ab");
        assert!(list[3].curve.is_some());
        let written = serde_json::to_string(&list).unwrap();
        for place in ["0.4321", "0.8765", table, "77"] {
            assert!(!written.contains(place), "{place}");
        }
        assert!(statement(&list, None).fr.0.contains("grain artificiel"));

        // Sans masque des personnes, rien n'est dit d'elles ; en Strict, elles n'ont rien reçu.
        let alone = operations(&whole, None, None).unwrap();
        assert!(alone.iter().all(|o| o.on_people.is_none()));
        let strict = operations(&whole, Some(&of(json!({}))), None).unwrap();
        let spared: Vec<_> = strict.iter().filter_map(|o| o.on_people).collect();
        assert_eq!(spared, [0.0; 4]);
        assert!(!statement(&[], None).fr.0.contains("grain"));
        let learnt = statement(&list, Some(("PULSE 2x", true)));
        for text in [&learnt.fr.0, &learnt.en.0] {
            assert!(text.contains("PULSE 2x") && text.len() <= 1000, "{text}");
        }
    }
}
