//! Mode de protection d'une photo (docs 05 et 19). Une seule commande le change, une photo à
//! la fois, et ouvrir une variante rend le sien, avec la même question : ni un import, ni un preset, ni une recette collée, ni un lot n'y touche.

use std::sync::TryLockError;

use rusqlite::Connection;
use tp_protocol::common::*;
use tp_protocol::hub::LocalText;
use tp_protocol::identity::*;
use tp_protocol::recipe::RecipeStepKind;

use crate::db::{Word, word};
use crate::fault::{Fault, Result};
use crate::policy::UNAVAILABLE;
use crate::recipe::{Revision, current_revision, make_current, recipe_of};
use crate::{Inner, lock};

/// Question posée dans une boîte de Windows. Le nom de la photo s'y montre ; il ne va jamais
/// dans le journal.
pub enum Question<'a> {
    /// Passer à un mode moins protecteur.
    WeakerMode {
        photo: &'a str,
        from: IdentityMode,
        to: IdentityMode,
    },
    /// Accepter un résultat dont la retouche locale s'écarte de la photo.
    AcceptResult { photo: &'a str },
    /// Dire qu'il n'y a personne là où l'application a vu quelqu'un.
    NobodyThere { photo: &'a str },
    /// Se connecter à Internet pour installer ce modèle.
    InstallModel {
        name: &'a LocalText,
        publisher: &'a str,
        license: &'a str,
        host: &'a str,
        bytes: u64,
    },
    /// Se servir d'un modèle dont l'application ne connaît ni l'origine ni les droits.
    ImportModel { file: &'a str, bytes: u64 },
    /// Remplacer le catalogue par une sauvegarde.
    RestoreBackup {
        created_at: &'a str,
        photos: u32,
        /// Photos du catalogue actuel, et celles que la sauvegarde n'a pas.
        now: u32,
        lost: u32,
        jobs: u32,
    },
    /// Au démarrage : le catalogue ne s'ouvre pas, cette copie peut le remplacer.
    Rescue {
        too_recent: bool,
        created_at: &'a str,
        photos: u32,
    },
    /// Installer une version plus récente. `host` : site d'où elle vient, si elle se télécharge.
    InstallUpdate {
        version: &'a str,
        from: &'a str,
        bytes: u64,
        host: Option<&'a str>,
        jobs: u32,
    },
    /// Revenir à la version d'avant. `copy` : date du catalogue qu'elle saura lire, s'il faut en
    /// changer.
    GoBack {
        version: &'a str,
        from: &'a str,
        copy: Option<&'a str>,
        jobs: u32,
    },
    /// Quitter le « local uniquement ».
    AllowServices,
    /// Porter le budget du mois à cette somme, en millionièmes de dollar.
    Budget { micros: u64 },
    /// Envoyer une photo, une fois, à un service payant.
    SendPhoto {
        photo: &'a str,
        service: &'a str,
        model: &'a str,
        /// `None` : le service ne la précise pas.
        version: Option<&'a str>,
        sent: PixelSize,
        made: PixelSize,
        /// `None` : personne ne sait d'avance ce que cela coûtera.
        estimate: Option<u64>,
        most: u64,
        minutes: u32,
    },
    /// Se connecter à un serveur d'outils externe.
    RegisterServer {
        name: &'a str,
        address: &'a str,
        token: bool,
    },
    /// Appeler un outil externe avec exactement ces arguments.
    CallTool {
        server: &'a str,
        tool: &'a str,
        arguments: &'a str,
    },
}

/// Force d'une protection, de la plus faible à la plus forte.
pub fn strength(mode: IdentityMode) -> u8 {
    match mode {
        IdentityMode::Restoration => 0,
        IdentityMode::Pro => 1,
        IdentityMode::Strict => 2,
        IdentityMode::Documentary => 3,
    }
}

/// Mode de la recette courante, et nom de la photo. Refuse une demande fondée sur un état
/// dépassé.
fn now(db: &Connection, r: &IdentitySetModeRequest) -> Result<(IdentityMode, String)> {
    if current_revision(db, r.asset_id)? != r.expected_revision_id {
        return Err(Fault::invalid("errors.changed_meanwhile"));
    }
    let sql = "SELECT r.policy_mode, a.name FROM assets a
               JOIN revisions r ON r.id = a.current_revision_id WHERE a.id = ?1";
    let read = |r: &rusqlite::Row<'_>| Ok((r.get::<_, Word<_>>(0)?.0, r.get(1)?));
    Ok(db.query_row(sql, [word(&r.asset_id)], read)?)
}

impl Inner {
    /// Pose une question à l'utilisateur, hors du catalogue. Une seule à la fois : une page
    /// pressée n'empile pas les boîtes.
    pub fn ask(&self, question: &Question<'_>) -> Result<bool> {
        let _one = match self.asking.try_lock() {
            Ok(one) => one,
            Err(TryLockError::Poisoned(one)) => one.into_inner(),
            Err(TryLockError::WouldBlock) => return Err(Fault::invalid("errors.question_open")),
        };
        let language = lock(&self.settings).display.language;
        Ok(self.host.confirm(question, language))
    }

    /// Un mode moins protecteur demande l'accord de l'utilisateur. Un mode plus protecteur
    /// ramène la retouche à ses bornes, et dit ce qu'il a changé.
    pub fn set_mode(&self, r: &IdentitySetModeRequest) -> Result<IdentitySetModeResponse> {
        if r.mode == IdentityMode::Restoration {
            return Err(UNAVAILABLE);
        }
        let (from, photo) = self.db(|db| now(db, r))?;
        let agreed = strength(r.mode) >= strength(from)
            || self.ask(&Question::WeakerMode {
                photo: &photo,
                from,
                to: r.mode,
            })?;
        if !agreed || r.mode == from {
            return Ok(IdentitySetModeResponse {
                applied: agreed,
                state: self.db(|db| self.state(db, r.asset_id))?,
                changes: Vec::new(),
            });
        }
        let response = self.transaction(|db| {
            // La photo a pu changer pendant que la question était affichée.
            now(db, r)?;
            let mut rules = self.rules(db, r.asset_id)?;
            rules.mode = r.mode;
            let checked = rules.check(&recipe_of(db, r.asset_id, r.expected_revision_id)?)?;
            // Une étape documentaire ne change plus : en sortir commence une variante (doc 05).
            let kind = if from == IdentityMode::Documentary {
                RecipeStepKind::Variant
            } else {
                RecipeStepKind::Mode
            };
            let step = Revision {
                asset: r.asset_id,
                parent: Some(r.expected_revision_id),
                mode: r.mode,
                kind,
            };
            make_current(db, &step, &checked.adjustments)?;
            // Autour des personnes et sur elles, un autre mode rend une autre image.
            let sql = "UPDATE assets SET thumb_hash = '' WHERE id = ?1 AND edited = 1";
            db.execute(sql, [word(&r.asset_id)])?;
            Ok(IdentitySetModeResponse {
                applied: true,
                state: self.state(db, r.asset_id)?,
                changes: checked.changes,
            })
        })?;
        self.redraw_thumbs();
        self.touch();
        Ok(response)
    }
}
