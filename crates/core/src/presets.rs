//! Styles : livrés, personnels, échangés par fichier. Un style ne contient que des réglages ;
//! la politique de protection passe après lui, comme pour un curseur (doc 10, doc 19).

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{ErrorKind, Read, Write};
use std::path::Path;
use std::sync::OnceLock;

use rusqlite::{Connection, OptionalExtension};
use serde_json::{Map, Value};
use tp_protocol::adjustments::Adjustments;
use tp_protocol::common::*;
use tp_protocol::decode;
use tp_protocol::identity::PolicyAction;
use tp_protocol::preset::*;
use tp_protocol::recipe::RecipeStepKind;

use crate::Inner;
use crate::cohorts::{Model, look_of, matched};
use crate::db::word;
use crate::fault::{Fault, Result};
use crate::jobs::{empty_report, reject};
use crate::names;
use crate::organize::Undo;
use crate::policy::{Checked, key};
use crate::profiles::known as known_table;
use crate::recipe::{Revision, current_revision, make_current, neutral_hash, recipe_of, shown};
use crate::time::{now_ms, text};
use crate::upscale::digest;

const SHIPPED: [&str; 16] = [
    include_str!("../presets/natural-01.terapreset"),
    include_str!("../presets/reportage-01.terapreset"),
    include_str!("../presets/institution-01.terapreset"),
    include_str!("../presets/studio-01.terapreset"),
    include_str!("../presets/warm-01.terapreset"),
    include_str!("../presets/daylight-01.terapreset"),
    include_str!("../presets/landscape-01.terapreset"),
    include_str!("../presets/drone-01.terapreset"),
    include_str!("../presets/lowlight-01.terapreset"),
    include_str!("../presets/archive-01.terapreset"),
    include_str!("../presets/cinema-01.terapreset"),
    include_str!("../presets/mono-01.terapreset"),
    include_str!("../presets/render-neutral-01.terapreset"),
    include_str!("../presets/render-slide-01.terapreset"),
    include_str!("../presets/render-negative-01.terapreset"),
    include_str!("../presets/render-press-01.terapreset"),
];
const EXTENSION: &str = "terapreset";
pub const MAX_FILE: usize = 256 << 10;
const MAX_PERSONAL: u32 = 500;
/// Version des réglages que cette application sait lire.
const READS_UP_TO: u32 = 1;

const UNKNOWN: Fault = Fault::missing("errors.preset_unknown");
const NOT_A_PRESET: Fault = Fault::invalid("files.not_a_preset");

const KELVIN: &str = "temperature_kelvin";
const SHIFT: &str = "temperature_shift";
const LIGHT: &[&str] = &[
    "exposure_ev",
    "auto_exposure_max_ev",
    "contrast",
    "highlights",
    "shadows",
    "whites",
    "blacks",
];
const COLOR: &[&str] = &[
    KELVIN,
    SHIFT,
    "tint",
    "saturation",
    "vibrance",
    "hsl",
    "split_tone",
    "monochrome",
    "lut",
];
const CURVES: &[&str] = &["curve_luma", "curve_red", "curve_green", "curve_blue"];
const DETAIL: &[&str] = &[
    "sharpen_amount",
    "sharpen_radius_px",
    "sharpen_threshold",
    "denoise_luma",
    "denoise_chroma",
    "moire",
    "deblock",
    "deblur",
    "hot_pixels",
    "chromatic_aberration",
];
const EFFECTS: &[&str] = &["local_contrast", "dehaze", "vignette", "grain"];
const FRAME: &[&str] = &["crop", "rotation_deg", "flip_horizontal", "perspective"];
const MASKS: &[&str] = &["masks"];
const REPAIRS: &[&str] = &["repairs"];
/// Propre à une photo : jamais dans un style.
const PRIVATE: [&[&str]; 4] = [FRAME, MASKS, REPAIRS, &[KELVIN]];

fn part(p: RecipePart) -> &'static [&'static str] {
    match p {
        RecipePart::Light => LIGHT,
        RecipePart::Color => COLOR,
        RecipePart::Curves => CURVES,
        RecipePart::Detail => DETAIL,
        RecipePart::Effects => EFFECTS,
        RecipePart::Frame => FRAME,
        RecipePart::Masks => MASKS,
        RecipePart::Repairs => REPAIRS,
    }
}

fn fields(a: &Adjustments) -> Result<Map<String, Value>> {
    match serde_json::to_value(a)? {
        Value::Object(map) => Ok(map),
        _ => Err(NOT_A_PRESET),
    }
}

fn adjustments(map: Map<String, Value>) -> Result<Adjustments> {
    Ok(serde_json::from_value(Value::Object(map))?)
}

/// Réglages dont la moitié a un sens : un nombre, neutre à zéro. Le rayon n'en est pas un.
fn fades(name: &str, value: &Value) -> bool {
    value.is_number() && !["sharpen_radius_px", "sharpen_threshold"].contains(&name)
}

/// Dose un style. À 0, la photo garde ses réglages ; à 1, ceux du style les remplacent.
/// Les réglages que le style ne nomme pas ne bougent jamais.
fn blend(base: &Adjustments, preset: &Preset, t: f64) -> Result<(Adjustments, Vec<MessageKey>)> {
    let mut out = fields(base)?;
    let mut skipped = Vec::new();
    if t <= 0.0 {
        return Ok((base.clone(), skipped));
    }
    let faded: HashSet<&str> = preset
        .intensity_interpolatable_keys
        .iter()
        .map(|k| k.0.as_str())
        .collect();
    for (name, wanted) in fields(&preset.parameters)? {
        // Un RAW dont la lumière est choisie en kelvins n'a pas de décalage relatif.
        if name == SHIFT && out.contains_key(KELVIN) {
            skipped.push(key(&name));
            continue;
        }
        let value = match wanted.as_f64() {
            Some(to) if faded.contains(name.as_str()) && fades(&name, &wanted) => {
                let from = out.get(&name).and_then(Value::as_f64).unwrap_or(0.0);
                // Trois décimales : plus fin que tous les curseurs.
                Value::from(((from + (to - from) * t) * 1000.0).round() / 1000.0)
            }
            _ => wanted,
        };
        out.insert(name, value);
    }
    Ok((adjustments(out)?, skipped))
}

/// Un style entier, posé sur une retouche.
pub fn worn(base: &Adjustments, preset: &Preset) -> Result<Adjustments> {
    Ok(blend(base, preset, 1.0)?.0)
}

/// Remplace ces parties de la retouche par celles d'une autre photo, valeurs neutres comprises.
pub fn copy(
    from: &Adjustments,
    to: &Adjustments,
    parts: &[RecipePart],
    same_light: bool,
) -> Result<Adjustments> {
    let (from, mut out) = (fields(from)?, fields(to)?);
    for name in parts.iter().flat_map(|p| part(*p)).copied() {
        // Kelvins d'un RAW et décalage d'un JPEG ne se comparent pas.
        if !same_light && [KELVIN, SHIFT].contains(&name) {
            continue;
        }
        match from.get(name) {
            Some(value) => out.insert(name.to_owned(), value.clone()),
            None => out.remove(name),
        };
    }
    adjustments(out)
}

/// Un style, sans rien de propre à une photo.
pub fn parse(file: &str) -> Result<Preset> {
    let preset: Preset = decode(file).map_err(|_| NOT_A_PRESET)?;
    if preset.compatible_app_version > READS_UP_TO {
        return Err(Fault::invalid("files.preset_too_new"));
    }
    let used = fields(&preset.parameters)?;
    if PRIVATE
        .iter()
        .any(|p| p.iter().any(|name| used.contains_key(*name)))
    {
        return Err(NOT_A_PRESET);
    }
    Ok(preset)
}

fn shipped() -> &'static [Preset] {
    static READ: OnceLock<Vec<Preset>> = OnceLock::new();
    READ.get_or_init(|| SHIPPED.iter().filter_map(|t| parse(t).ok()).collect())
}

fn personal(db: &Connection, id: &Slug) -> Result<Option<Preset>> {
    let sql = "SELECT preset_json FROM presets WHERE id = ?1";
    let row: Option<String> = db.query_row(sql, [&id.0], |r| r.get(0)).optional()?;
    Ok(row.map(|t| serde_json::from_str(&t)).transpose()?)
}

pub fn find(db: &Connection, id: &Slug) -> Result<Preset> {
    match shipped().iter().find(|p| p.id == *id) {
        Some(p) => Ok(p.clone()),
        None => personal(db, id)?.ok_or(UNKNOWN),
    }
}

pub fn store(db: &Connection, preset: &Preset) -> Result<()> {
    let count: u32 = db.query_row(
        "SELECT count(*) FROM presets WHERE id <> ?1",
        [&preset.id.0],
        |r| r.get(0),
    )?;
    if count >= MAX_PERSONAL {
        return Err(Fault::invalid("errors.too_many_presets"));
    }
    db.execute(
        "INSERT INTO presets(id, preset_json, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)
         ON CONFLICT(id) DO UPDATE SET preset_json = ?2, updated_at = ?3",
        (&preset.id.0, serde_json::to_string(preset)?, now_ms()),
    )?;
    Ok(())
}

fn own_id() -> Slug {
    let id = word(&JobId::random());
    Slug(format!("style-{}", id.split('-').next().unwrap_or("0")))
}

fn list(db: &Connection) -> Result<PresetListResponse> {
    let mut q = db.prepare("SELECT id FROM preset_favorites")?;
    let favorites = q
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<HashSet<String>>>()?;
    let item = |preset: Preset, origin| PresetItem {
        favorite: favorites.contains(&preset.id.0),
        preset: Box::new(preset),
        origin,
    };
    let mut items: Vec<_> = shipped()
        .iter()
        .map(|p| item(p.clone(), PresetOrigin::Builtin))
        .collect();
    let mut q =
        db.prepare("SELECT preset_json FROM presets WHERE hidden = 0 ORDER BY created_at, id")?;
    for json in q.query_map([], |r| r.get::<_, String>(0))? {
        items.push(item(serde_json::from_str(&json?)?, PresetOrigin::User));
    }
    Ok(PresetListResponse { items })
}

/// Une table de couleurs citée par un style personnel doit être gardée.
pub fn uses_table(db: &Connection, id: &str) -> Result<bool> {
    let mut q = db.prepare("SELECT 1 FROM presets WHERE instr(preset_json, ?1) > 0")?;
    Ok(q.exists([id])?)
}

impl Inner {
    pub fn list_presets(&self) -> Result<PresetListResponse> {
        self.db(list)
    }

    pub fn apply_preset(&self, r: &PresetApplyRequest) -> Result<PresetApplyResponse> {
        self.db(|db| {
            let preset = find(db, &r.preset_id)?;
            let (wanted, skipped) = blend(&r.adjustments, &preset, r.intensity.0)?;
            let (rules, seen) = self.known(db, r.asset_id, None)?;
            let check = shown(rules.check(&wanted)?, seen.as_ref());
            Ok(PresetApplyResponse { check, skipped })
        })
    }

    pub fn save_preset(&self, r: &PresetSaveRequest) -> Result<PresetListResponse> {
        let mut kept = fields(&r.adjustments)?;
        for name in PRIVATE.iter().flat_map(|p| p.iter()) {
            kept.remove(*name);
        }
        if kept.is_empty() {
            return Err(Fault::invalid("errors.preset_empty"));
        }
        let numbers = kept.iter().filter(|(name, v)| fades(name, v));
        let keys = numbers.map(|(name, _)| Slug(name.clone())).collect();
        self.transaction(|db| {
            let old = match &r.preset_id {
                Some(id) => Some(personal(db, id)?.ok_or(UNKNOWN)?),
                None => None,
            };
            let parameters = adjustments(kept)?;
            known_table(db, &parameters)?;
            store(
                db,
                &Preset {
                    schema_version: SchemaV1,
                    version: old.as_ref().map_or(1, |p| p.version.saturating_add(1)),
                    created_at: old
                        .as_ref()
                        .map_or_else(|| text(now_ms()), |p| p.created_at.clone()),
                    id: old.map_or_else(own_id, |p| p.id),
                    name: DisplayText(r.name.0.trim().to_owned()),
                    // Rien sur l'utilisateur : le fichier peut être donné à quelqu'un.
                    author: DisplayText("-".into()),
                    description: r.description.clone(),
                    license: DisplayText("-".into()),
                    intent: Slug("personal".into()),
                    compatible_app_version: READS_UP_TO,
                    parameters,
                    intensity_interpolatable_keys: keys,
                    required_capabilities: Vec::new(),
                    policy: Inherit,
                },
            )?;
            list(db)
        })
    }

    pub fn mark_preset(&self, r: &PresetFavoriteRequest) -> Result<PresetListResponse> {
        self.transaction(|db| {
            find(db, &r.preset_id)?;
            let sql = if r.favorite {
                "INSERT OR IGNORE INTO preset_favorites(id) VALUES (?1)"
            } else {
                "DELETE FROM preset_favorites WHERE id = ?1"
            };
            db.execute(sql, [&r.preset_id.0])?;
            list(db)
        })
    }

    pub fn delete_preset(&self, r: &PresetDeleteRequest) -> Result<PresetListResponse> {
        self.transaction(|db| {
            if db.execute("DELETE FROM presets WHERE id = ?1", [&r.preset_id.0])? == 0 {
                return Err(UNKNOWN);
            }
            db.execute(
                "DELETE FROM preset_favorites WHERE id = ?1",
                [&r.preset_id.0],
            )?;
            list(db)
        })
    }

    pub fn import_presets(&self, r: &PresetImportRequest) -> Result<PresetImportResponse> {
        let paths = r.grant_ids.iter().map(|g| self.granted(*g, None));
        let paths = paths.collect::<Result<Vec<_>>>()?;
        let (mut added, mut refused) = (HashSet::new(), empty_report());
        for path in paths {
            match self.import_preset(&path) {
                Ok(id) => {
                    added.insert(id);
                }
                Err(e) => {
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    let key = match e.key {
                        k if k.starts_with("files.") => k,
                        "errors.profile_unknown" => "files.preset_table",
                        "errors.too_many_presets" => "files.too_many",
                        _ => "files.unreadable",
                    };
                    reject(&mut refused, &name, key);
                }
            }
        }
        let mut items = self.list_presets()?.items;
        items.retain(|i| added.contains(&i.preset.id));
        items.truncate(100);
        Ok(PresetImportResponse {
            items,
            refused: refused.items,
        })
    }

    fn import_preset(&self, path: &Path) -> Result<Slug> {
        let mut data = String::new();
        let read = File::open(path)?
            .take(MAX_FILE as u64 + 1)
            .read_to_string(&mut data);
        match read {
            Err(e) if e.kind() == ErrorKind::InvalidData => return Err(NOT_A_PRESET),
            other => other?,
        };
        if data.len() > MAX_FILE {
            return Err(Fault::invalid("files.too_large"));
        }
        let mut preset = parse(&data)?;
        self.transaction(|db| {
            known_table(db, &preset.parameters)?;
            let taken = match find(db, &preset.id) {
                Ok(known) if known == preset => return Ok(preset.id.clone()),
                Ok(_) => true,
                Err(e) if e == UNKNOWN => false,
                Err(e) => return Err(e),
            };
            // Le même nom technique pour un autre contenu : rien n'est remplacé.
            if taken {
                preset.id = own_id();
            }
            store(db, &preset)?;
            Ok(preset.id.clone())
        })
    }

    pub fn export_preset(&self, r: &PresetExportRequest) -> Result<PresetExportResponse> {
        let folder = self.granted(
            r.folder_grant_id,
            Some(tp_protocol::commands::GrantKind::Folder),
        )?;
        let mut preset = self.db(|db| find(db, &r.preset_id))?;
        let without_table = preset.parameters.lut.take().is_some();
        if fields(&preset.parameters)?.is_empty() {
            return Err(Fault::invalid("errors.preset_only_table"));
        }
        let stem = names::clean(&preset.name.0);
        let draft = folder.join(format!(".{}.partial", word(&JobId::random())));
        let mut file = File::create_new(&draft)?;
        let written = file
            .write_all(serde_json::to_string_pretty(&preset)?.as_bytes())
            .and_then(|()| file.sync_all());
        drop(file);
        let named = written.and_then(|()| names::publish_free(&draft, &folder, &stem, EXTENSION));
        if named.is_err() {
            let _ = fs::remove_file(&draft);
        }
        Ok(PresetExportResponse {
            file_name: names::display(&named?),
            without_table,
        })
    }

    /// Reporte un style, ou la retouche d'une photo, sur d'autres. Chaque photo garde ses
    /// propres bornes et son mode. Tout s'annule d'un coup.
    pub fn spread(&self, r: &RecipeSpreadRequest) -> Result<RecipeSpreadResponse> {
        enum From {
            Preset(Box<Preset>, f64),
            Photo(AssetId, Box<Adjustments>, bool, Vec<RecipePart>),
            Settings(Box<Adjustments>, Vec<RecipePart>),
            Suggestions,
            Match(AssetId, Box<Model>),
        }
        let (mut limited, mut refused) = (0, 0);
        let mut reduced: Vec<MessageKey> = Vec::new();
        // Une étape copiée se colle aussi sur sa propre photo, qui a pu changer depuis.
        let earlier = matches!(
            &r.source,
            SpreadSource::Photo {
                revision_id: Some(_),
                ..
            }
        );
        let receipt = self.arrange(|db, undo| {
            let from = match &r.source {
                SpreadSource::Preset {
                    preset_id,
                    intensity,
                } => From::Preset(Box::new(find(db, preset_id)?), intensity.0),
                SpreadSource::Photo {
                    asset_id,
                    revision_id,
                    parts,
                } => {
                    let now = current_revision(db, *asset_id)?;
                    let recipe = recipe_of(db, *asset_id, revision_id.unwrap_or(now))?;
                    let raw = self.rules(db, *asset_id)?.shot_kelvin.is_some();
                    From::Photo(*asset_id, Box::new(recipe), raw, parts.clone())
                }
                SpreadSource::Settings { adjustments, parts } => {
                    From::Settings(adjustments.clone(), parts.clone())
                }
                SpreadSource::Suggestions {} => From::Suggestions,
                SpreadSource::Match { asset_id } => {
                    let look = look_of(db, *asset_id)?;
                    let model = Model {
                        recipe: recipe_of(db, *asset_id, current_revision(db, *asset_id)?)?,
                        shot_kelvin: self.rules(db, *asset_id)?.shot_kelvin,
                        look: look.ok_or(Fault::invalid("errors.not_measured"))?,
                    };
                    From::Match(*asset_id, Box::new(model))
                }
            };
            for asset in &r.asset_ids {
                let current = current_revision(db, *asset)?;
                let before = recipe_of(db, *asset, current)?;
                let rules = self.rules(db, *asset)?;
                let wanted = match &from {
                    From::Preset(preset, t) => blend(&before, preset, *t)?.0,
                    From::Suggestions => self.improved(db, *asset, &before)?,
                    From::Settings(given, parts) => copy(given, &before, parts, true)?,
                    From::Photo(source, ..) | From::Match(source, _)
                        if source == asset && !earlier =>
                    {
                        continue;
                    }
                    From::Match(_, model) => match look_of(db, *asset)? {
                        Some(look) => matched(model, &before, &look, rules.shot_kelvin)?,
                        None => continue,
                    },
                    From::Photo(_, recipe, raw, parts) => {
                        copy(recipe, &before, parts, *raw == rules.shot_kelvin.is_some())?
                    }
                };
                let checked: Checked = rules.check(&wanted)?;
                if checked.decision.action == PolicyAction::Deny {
                    refused += 1;
                    continue;
                }
                let json = serde_json::to_string(&checked.adjustments)?;
                if digest(&json) == digest(&serde_json::to_string(&before)?) {
                    continue;
                }
                limited += u32::from(!checked.changes.is_empty());
                for change in &checked.changes {
                    if reduced.len() < 64 && !reduced.contains(&change.key) {
                        reduced.push(change.key.clone());
                    }
                }
                let step = Revision {
                    asset: *asset,
                    parent: Some(current),
                    mode: rules.mode,
                    kind: RecipeStepKind::Edit,
                };
                let new = make_current(db, &step, &checked.adjustments)?;
                back(undo, *asset, new, current);
            }
            Ok(())
        })?;
        self.redraw_thumbs();
        Ok(RecipeSpreadResponse {
            change_id: receipt.change_id,
            changed: receipt.changed,
            limited,
            reduced,
            refused,
        })
    }
}

/// Rend sa recette à la photo, sauf si elle a été retouchée depuis.
pub fn back(undo: &mut Undo, asset: AssetId, new: RevisionId, old: RevisionId) {
    let sql = "UPDATE assets SET current_revision_id = ?3, edited =
                 (SELECT recipe_hash <> ?4 FROM revisions WHERE id = ?3)
               WHERE id = ?1 AND current_revision_id = ?2";
    let values = [word(&asset), word(&new), word(&old), neutral_hash()];
    undo.push(word(&asset), sql, values.map(Into::into).to_vec());
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use serde_json::json;

    fn recipe(v: Value) -> Adjustments {
        serde_json::from_value(v).unwrap()
    }

    #[test]
    fn every_shipped_preset_is_read_and_distinct() {
        for text in SHIPPED {
            let p = parse(text).unwrap();
            assert!(!fields(&p.parameters).unwrap().is_empty());
        }
        let ids: HashSet<_> = shipped().iter().map(|p| &p.id.0).collect();
        let looks: HashSet<_> = shipped()
            .iter()
            .map(|p| serde_json::to_string(&p.parameters).unwrap())
            .collect();
        assert_eq!((ids.len(), looks.len()), (SHIPPED.len(), SHIPPED.len()));
    }

    #[test]
    fn intensity_goes_from_the_photo_to_the_preset() {
        let natural = shipped().iter().find(|p| p.id.0 == "natural-01").unwrap();
        let base = recipe(json!({"contrast": 25.0, "tint": 3.0}));
        assert_eq!(blend(&base, natural, 0.0).unwrap().0, base);
        let half = blend(&base, natural, 0.5).unwrap().0;
        assert_eq!(half.contrast.unwrap().0, 15.0);
        assert_eq!(half.highlights.unwrap().0, -4.0);
        let full = blend(&base, natural, 1.0).unwrap().0;
        assert_eq!((full.contrast.unwrap().0, full.tint.unwrap().0), (5.0, 3.0));
    }

    #[test]
    fn a_raw_keeps_its_own_light() {
        let warm = shipped().iter().find(|p| p.id.0 == "warm-01").unwrap();
        let raw = recipe(json!({"temperature_kelvin": 5200.0}));
        let (done, skipped) = blend(&raw, warm, 1.0).unwrap();
        assert_eq!(done.temperature_kelvin.unwrap().0, 5200.0);
        assert!(done.temperature_shift.is_none());
        assert_eq!(skipped, vec![key(SHIFT)]);
        let jpeg = recipe(json!({"temperature_shift": 9.0}));
        let copied = copy(&raw, &jpeg, &[RecipePart::Color], false).unwrap();
        assert_eq!(copied, jpeg);
    }

    #[test]
    fn copying_a_part_leaves_the_others_and_clears_what_is_neutral() {
        let from = recipe(json!({"exposure_ev": 0.5}));
        let to = recipe(json!({"contrast": 10.0, "saturation": 4.0, "rotation_deg": 2.0}));
        let done = copy(&from, &to, &[RecipePart::Light], true).unwrap();
        assert_eq!(
            done,
            recipe(json!({"exposure_ev": 0.5, "saturation": 4.0, "rotation_deg": 2.0}))
        );
    }

    #[test]
    fn every_setting_belongs_to_one_part() {
        let parts = [LIGHT, COLOR, CURVES, DETAIL, EFFECTS, FRAME, MASKS, REPAIRS].concat();
        let schema = serde_json::to_value(schemars::schema_for!(Adjustments)).unwrap();
        let mut known: Vec<_> = schema["properties"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        let mut listed = parts;
        known.sort_unstable();
        listed.sort_unstable();
        assert_eq!(listed, known);
    }

    #[test]
    fn a_file_with_a_frame_a_mode_or_an_address_is_refused() {
        let good: Value = serde_json::from_str(SHIPPED[0]).unwrap();
        for (at, value) in [
            ("parameters", json!({"rotation_deg": 3.0})),
            ("parameters", json!({"identity_mode": "PRO"})),
            ("policy", json!("PRO")),
            ("downloadUrl", json!("https://example.org")),
        ] {
            let mut bad = good.clone();
            bad[at] = value;
            if at == "parameters" {
                bad["intensityInterpolatableKeys"] = json!([]);
            }
            assert_eq!(parse(&bad.to_string()).unwrap_err(), NOT_A_PRESET, "{at}");
        }
        let mut newer = good;
        newer["compatibleAppVersion"] = json!(2);
        assert_eq!(
            parse(&newer.to_string()).unwrap_err().key,
            "files.preset_too_new"
        );
    }
}
