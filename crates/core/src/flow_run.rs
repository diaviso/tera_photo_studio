//! Un enchaînement lancé sur des photos (ADR-20). Il n'a pas de chemin à lui : chaque photo
//! reçoit une retouche ordinaire et annulable, puis passe par le même travail, le même contrôle
//! et le même export que si tout avait été fait à la main.

use std::path::PathBuf;

use rusqlite::{Connection, OptionalExtension as _};
use tp_protocol::commands::*;
use tp_protocol::common::*;
use tp_protocol::flow::StepState;
use tp_protocol::identity::PolicyAction;
use tp_protocol::recipe::RecipeStepKind;
use tp_protocol::workflow::{DetailStrength, IfUnavailable};

use crate::Inner;
use crate::db::{Word, word};
use crate::export::{longest, queue_export, too_large};
use crate::fault::{Fault, Result};
use crate::flows::{runnable, stored};
use crate::jobs::read;
use crate::organize::Undo;
use crate::presets::back;
use crate::recipe::{Revision, current_revision, make_current};
use crate::size::work_bytes;
use crate::upscale::{Files, Step, Tally};

/// Les fichiers d'un enchaînement prennent le nom de la photo et sa taille, comme à l'écran Exporter.
const NAME: &str = "{stem}_{width}x{height}";

/// Fichier écrit par chaque profil livré (doc 10).
pub fn rendition(profile: &str) -> Option<RenditionSpec> {
    let (format, bit_depth, quality) = match profile {
        "web-jpeg" => (OutputFormat::Jpeg, BitDepth::Eight, Some(88)),
        "same-size-jpeg" => (OutputFormat::Jpeg, BitDepth::Eight, Some(100)),
        "print-tiff" => (OutputFormat::Tiff, BitDepth::Sixteen, None),
        "archive-png" => (OutputFormat::Png, BitDepth::Sixteen, None),
        "share-webp" => (OutputFormat::Webp, BitDepth::Eight, None),
        _ => return None,
    };
    Some(RenditionSpec {
        dimension: None,
        upscale_only: false,
        format,
        bit_depth,
        quality,
        color: OutputColor::Srgb,
        metadata: MetadataPolicy::WithoutGps,
        watermark_id: None,
    })
}

/// Le dosage est plafonné par la politique ; la dérive est mesurée après coup (ADR-19).
pub fn detail(strength: DetailStrength) -> EnhanceRequest {
    EnhanceRequest {
        strength: match strength {
            DetailStrength::Named(_) => Unit(1.0),
            DetailStrength::Value(v) => v,
        },
        processor_only: false,
        model: None,
    }
}

impl Inner {
    /// Prépare chaque photo sans rien changer : tout est écrit au lancement.
    pub fn plan_flow(&self, r: &BatchPlanRequest) -> Result<BatchPlanResponse> {
        // La taille et l'IA viennent de l'enchaînement, pas de la demande.
        if r.dimension.is_some() || r.enhance.is_some() {
            return Err(Fault::invalid("errors.invalid_request"));
        }
        let (id, version) = (&r.workflow.workflow_id, Some(r.workflow.version));
        let flow = self.db(|db| stored(db, id, version))?.workflow;
        let chain = runnable(&flow)?;
        let profiles: Vec<_> = chain.exports.iter().map(|p| (*p).clone()).collect();
        // Sans dossier, c'est un essai : les résultats se regardent, aucun fichier n'est écrit.
        let files = match r.folder_grant_id {
            None => None,
            Some(folder) => {
                let folder = self.export_folder(folder)?;
                let folder = folder.to_str().ok_or(Fault::invalid("files.unreadable"))?;
                Some(Files {
                    folder: folder.to_owned(),
                    profiles: profiles.clone(),
                })
            }
        };
        let mut tally = Tally::default();
        let sources = self.check_sources(&r.asset_ids)?;
        for asset in &r.asset_ids {
            if sources
                .get(asset)
                .is_none_or(|s| *s == AssetStatus::Missing)
            {
                tally.refuse("plan.source_missing");
                continue;
            }
            let (revision, followed) = self.db(|db| {
                let now = current_revision(db, *asset)?;
                Ok((now, self.follow(db, &flow, &chain, *asset)?))
            })?;
            if let Some(why) = followed.refused {
                tally.refuse(why);
                continue;
            }
            let photo = followed.photo;
            let Some(size) = photo.size else { continue };
            // Un format trop petit se dit avant le calcul, pas après.
            let side = size.width.max(size.height);
            let formats = profiles.iter().filter_map(|p| rendition(&p.0));
            if let Some(r) = formats.into_iter().find(|r| side > longest(r.format)) {
                tally.refuse(too_large(r.format));
                continue;
            }
            let asked = chain.enhance.map(|(_, p)| p);
            let strict = asked.is_some_and(|p| p.if_unavailable == IfUnavailable::Fail);
            let enhance = match (followed.enhance, asked) {
                (Some((StepState::Runs, _)), Some(p)) => Some(detail(p.detail_strength)),
                (Some((StepState::Unavailable, Some(why))), _) => {
                    tally.refuse(why);
                    if strict {
                        continue;
                    }
                    // La photo se fait quand même, par la méthode classique.
                    None
                }
                _ => None,
            };
            let (whole, channels) = self.asset_size(*asset)?;
            let mut needed = work_bytes(whole, channels) + work_bytes(size, channels);
            if enhance.is_some() {
                needed += work_bytes(photo.check.size, 3) + work_bytes(size, 3);
                tally.enhanced = true;
            }
            let step = Step {
                asset: *asset,
                revision,
                size,
                artifact: ArtifactId::random(),
                develop: chain.resample.is_none(),
                enhance,
                strict,
                sent: None,
                recipe: Some(Box::new(followed.recipe)),
                files: files.clone(),
            };
            tally.add(step, needed);
        }
        self.conclude(tally, r.asset_ids.len())
    }

    /// Donne sa retouche à la photo juste avant son travail. Une photo retouchée depuis le plan
    /// arrête tout : l'utilisateur a changé d'avis entre-temps.
    pub fn dress(&self, db: &Connection, undo: &mut Undo, step: &mut Step) -> Result<()> {
        let Some(recipe) = step.recipe.take() else {
            return Ok(());
        };
        if current_revision(db, step.asset)? != step.revision {
            return Err(Fault::invalid("errors.changed_meanwhile"));
        }
        // La confirmation ou le mode ont pu changer sans toucher à la retouche.
        let rules = self.rules(db, step.asset)?;
        let checked = rules.check(&recipe)?;
        let same = serde_json::to_string(&checked.adjustments)? == serde_json::to_string(&recipe)?;
        if checked.decision.action == PolicyAction::Deny || !same {
            return Err(Fault::invalid("errors.changed_meanwhile"));
        }
        let before = crate::recipe::recipe_of(db, step.asset, step.revision)?;
        if serde_json::to_string(&before)? == serde_json::to_string(&recipe)? {
            return Ok(());
        }
        let mode: IdentityMode = rules.mode;
        let made = Revision {
            asset: step.asset,
            parent: Some(step.revision),
            mode,
            kind: RecipeStepKind::Edit,
        };
        let new = make_current(db, &made, &recipe)?;
        back(undo, step.asset, new, step.revision);
        step.revision = new;
        Ok(())
    }

    /// Écrit les fichiers voulus par l'enchaînement, dès que le résultat est permis : contrôle
    /// passé, ou avis favorable de l'utilisateur. Le travail retient l'export qu'il a lancé :
    /// il n'y en a jamais deux.
    pub fn deliver(&self, job: JobId) -> Result<()> {
        let Some(step) = self.db(|db| owed(db, job))? else {
            return Ok(());
        };
        if let Some(sent) = step.sent {
            // L'utilisateur avait refusé ce résultat entre-temps, puis l'a accepté.
            let export = self.db(|db| read(db, sent))?;
            if matches!(export.state, JobState::Failed | JobState::Cancelled) {
                self.retry(sent, export.version)?;
            }
            return Ok(());
        }
        let Some(files) = step.files else {
            return Ok(());
        };
        let folder = PathBuf::from(files.folder);
        if !folder.is_dir() {
            return Err(Fault::missing("errors.folder_missing"));
        }
        let renditions = files.profiles.iter().filter_map(|p| rendition(&p.0));
        let renditions = renditions.collect::<Vec<_>>();
        let plan = self.plan_files(folder, &[step.artifact], &renditions, (NAME, false))?;
        let start = ExportStartRequest {
            plan_id: plan.plan_id,
            plan_hash: plan.plan_hash,
            collision: CollisionPolicy::Rename,
        };
        self.transaction(|db| {
            // Un autre appel a pu les lancer pendant la préparation.
            if owed(db, job)?.is_none_or(|s| s.sent.is_some()) {
                return Ok(());
            }
            let sent = queue_export(db, &start)?.job_id;
            db.execute(
                "UPDATE jobs SET body = json_set(body, '$.sent', ?2) WHERE id = ?1",
                (word(&job), word(&sent)),
            )?;
            Ok(())
        })?;
        self.wake();
        Ok(())
    }

    /// Résultats terminés dont les fichiers ne sont pas partis : l'application s'est arrêtée
    /// entre les deux.
    pub fn deliver_late(&self) -> Result<()> {
        let sql = "SELECT id FROM jobs WHERE state = 'completed' AND kind IN ('upscale', 'develop')
                     AND json_extract(body, '$.files') IS NOT NULL
                     AND json_extract(body, '$.sent') IS NULL ORDER BY seq";
        let late = self.db(|db| {
            let mut q = db.prepare(sql)?;
            let ids = q.query_map([], |r| Ok(r.get::<_, Word<JobId>>(0)?.0))?;
            Ok(ids.collect::<rusqlite::Result<Vec<_>>>()?)
        })?;
        for job in late {
            self.hand_over(job)?;
        }
        Ok(())
    }
}

/// Travail terminé d'un enchaînement.
fn owed(db: &Connection, job: JobId) -> Result<Option<Step>> {
    let sql = "SELECT body FROM jobs WHERE id = ?1 AND state = 'completed'
                 AND kind IN ('upscale', 'develop')";
    let body: Option<String> = db.query_row(sql, [word(&job)], |r| r.get(0)).optional()?;
    Ok(body.map(|b| serde_json::from_str(&b)).transpose()?)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn every_profile_writes_a_file_we_know_how_to_check() {
        for p in crate::flows::PROFILES {
            let r = rendition(p).unwrap();
            assert!(r.problems("").is_empty(), "{p}");
            assert!(crate::export::delivered(&r), "{p}");
        }
        assert!(rendition("autre").is_none());
    }
}
