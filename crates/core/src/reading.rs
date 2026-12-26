//! Courtes lectures confiées au moteur isolé : la légende d'une photo, un profil importé.
//!
//! Elles passent par la file des aperçus, dont le moteur est déjà prêt. La commande attend la
//! réponse, comme pour la pipette.

use std::fs;
use std::sync::mpsc::{SyncSender, sync_channel};

use tp_protocol::commands::AssetGetRequest;
use tp_protocol::common::*;
use tp_protocol::legend::Legend;
use tp_protocol::worker::{Operation, WorkerResult};

use crate::engine::Engine;
use crate::fault::{Fault, Result};
use crate::preview::Wanted;
use crate::store::Task;
use crate::{Inner, lock};

/// Ce qu'il faut lire.
pub enum Subject {
    /// L'original d'une photo, copié pour le moteur le temps de la lecture.
    Photo(AssetId),
    /// Fichier déjà posé là où le moteur peut le lire : nom et empreinte.
    Lent(String, String),
}

pub struct Reading {
    subject: Subject,
    step: Operation,
    reply: SyncSender<Result<WorkerResult>>,
}

impl Inner {
    /// Ce que l'auteur a écrit dans le fichier de la photo. Relu à chaque fois : le catalogue
    /// n'en garde pas de copie.
    pub fn legend(&self, r: &AssetGetRequest) -> Result<Legend> {
        let subject = Subject::Photo(r.asset_id);
        match self.read_apart(subject, Operation::ImageProbe(Empty {}))? {
            WorkerResult::Probe { info, .. } => Ok(info.legend.map(|l| *l).unwrap_or_default()),
            _ => Err(Fault::ENGINE),
        }
    }

    pub fn read_apart(&self, subject: Subject, step: Operation) -> Result<WorkerResult> {
        let (reply, answer) = sync_channel(1);
        let reading = Reading {
            subject,
            step,
            reply,
        };
        lock(&self.previews).push_back(Wanted::Read(Box::new(reading)));
        self.preview_wake.notify_all();
        self.wait(&answer)
    }

    /// Appelée par la file des aperçus.
    pub fn read_for(&self, engine: &mut Engine, r: &Reading) {
        let read = match self.read_once(engine, r) {
            // Le moteur a pu tomber sur une autre image : un second essai suffit.
            Err(e) if e.transient() => self.read_once(engine, r),
            other => other,
        };
        // Personne n'attend plus si la commande a perdu patience.
        let _ = r.reply.send(read);
    }

    fn read_once(&self, engine: &mut Engine, r: &Reading) -> Result<WorkerResult> {
        let job = JobId::random();
        let cancelled = || self.stopping();
        let mut task = Task {
            engine,
            job,
            cancelled: &cancelled,
            progress: &mut |_, _, _| {},
        };
        let asset = match &r.subject {
            Subject::Photo(asset) => *asset,
            Subject::Lent(name, sha) => {
                let inputs = vec![(name.clone(), sha.clone())];
                return task.run(self, r.step.clone(), inputs, None, 0);
            }
        };
        let folder = self.folders.job(job);
        fs::create_dir_all(&folder)?;
        let read = self
            .copy_source(&task, asset, "source.bin")
            .and_then(|sha| {
                let inputs = vec![(task.path("source.bin"), sha)];
                task.run(self, r.step.clone(), inputs, None, 0)
            });
        let _ = fs::remove_dir_all(&folder);
        read
    }
}
