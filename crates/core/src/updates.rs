//! Mises à jour de l'application (ADR-08, ADR-22).
//!
//! Une annonce signée dit quelle version existe et quelle empreinte a son installateur. Rien
//! n'est lancé sans cette signature, cette empreinte et l'accord de l'utilisateur. Aucune
//! connexion ne part d'ici sans une demande, et aucune adresse n'est connue tant que l'éditeur
//! n'en fixe pas une à la construction.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tp_image_core::raster::hex;
use tp_protocol::care::*;
use tp_protocol::commands::GrantKind;
use tp_protocol::common::*;
use tp_protocol::decode;
use tp_protocol::settings::BackupKind;

use crate::db::SCHEMA;
use crate::export::copy_out;
use crate::fault::{Fault, Result};
use crate::hub::{Address, Web, genuine};
use crate::link::Shipped;
use crate::mode::Question;
use crate::time::now_ms;
use crate::{Inner, backup, lock};

/// Signé avec l'annonce : une signature faite pour autre chose ne vaut rien ici.
const PURPOSE: &[u8] = b"TeraPhoto Studio, mise a jour 1\n";
/// Annonce gardée à côté de son installateur, sous `updates/<version>/`.
const NOTICE: &str = "annonce.teramaj";
const INSTALLER: &str = "installateur.exe";
const PARTIAL: &str = ".partial";
const MAX_NOTICE: u64 = 64 << 10;

const NO_KEY: Fault = Fault::invalid("updates.no_key");
const ALTERED: Fault = Fault::invalid("updates.altered");
const NOT_NEWER: Fault = Fault::invalid("updates.not_newer");
const NETWORK: Fault = Fault::new(ErrorCode::Network, "updates.network");

/// Ce que l'éditeur fixe à la construction.
#[derive(Clone)]
pub struct Updates {
    /// Clés publiques, en hexadécimal. Vide : aucune mise à jour n'est acceptée.
    pub keys: Vec<String>,
    /// Adresse de l'annonce. `None` : seul un fichier choisi par l'utilisateur peut servir.
    pub url: Option<String>,
    pub web: Arc<dyn Web>,
}

/// Fichier `.teramaj` : l'annonce, mot pour mot, et sa signature en hexadécimal.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SignedNotice {
    pub manifest: String,
    pub signature: String,
}

/// Où prendre l'installateur.
#[derive(Clone)]
enum Source {
    File(PathBuf),
    Site(Address),
}

#[derive(Clone)]
pub struct Found {
    manifest: UpdateManifest,
    notice: Vec<u8>,
    from: Source,
}

/// Ce que l'éditeur signe.
pub fn signed_message(manifest: &str) -> Vec<u8> {
    [PURPOSE, manifest.as_bytes()].concat()
}

/// Lit une annonce signée par l'une de ces clés.
pub fn open(notice: &[u8], keys: &[String]) -> Result<UpdateManifest> {
    if keys.is_empty() {
        return Err(NO_KEY);
    }
    let signed: SignedNotice = serde_json::from_slice(notice).map_err(|_| ALTERED)?;
    if !genuine(&signed_message(&signed.manifest), &signed.signature, keys) {
        return Err(ALTERED);
    }
    decode(&signed.manifest).map_err(|_| ALTERED)
}

/// `0.9.12` : trois nombres, comparés un par un.
fn rank(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.split('.').map(|p| p.parse().ok());
    let rank = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(rank)
}

fn offer(m: &UpdateManifest) -> UpdateOffer {
    UpdateOffer {
        version: m.version.clone(),
        published_at: m.published_at.clone(),
        size_bytes: m.size_bytes,
        notes: m.notes.clone(),
    }
}

/// Un fichier court, en entier ou pas du tout.
fn short(from: impl Read) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    from.take(MAX_NOTICE + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_NOTICE {
        return Err(ALTERED);
    }
    Ok(bytes)
}

/// Demande un fichier entier, sans suivre aucun renvoi.
fn ask(web: &dyn Web, at: &Address) -> Result<crate::Reply> {
    let reply = web.get(&at.host, &at.target, 0, None);
    let reply = reply.map_err(|_| NETWORK)?;
    if reply.status == 200 {
        Ok(reply)
    } else {
        Err(NETWORK)
    }
}

impl Inner {
    fn updates_folder(&self) -> PathBuf {
        self.folders.data.join("updates")
    }

    fn update_keys(&self) -> &[String] {
        self.config
            .updates
            .as_ref()
            .map_or(&[], |u| u.keys.as_slice())
    }

    /// Installateurs gardés dont l'annonce est toujours valable.
    fn kept_updates(&self) -> Vec<(UpdateManifest, PathBuf)> {
        let entries = fs::read_dir(self.updates_folder()).into_iter().flatten();
        let kept = entries.flatten().filter_map(|e| {
            let folder = e.path();
            let notice = short(File::open(folder.join(NOTICE)).ok()?).ok()?;
            let m = open(&notice, self.update_keys()).ok()?;
            let size = fs::metadata(folder.join(INSTALLER)).ok()?.len();
            let named = folder.file_name()?.to_str()? == m.version.0;
            (named && size == m.size_bytes).then_some((m, folder))
        });
        kept.collect()
    }

    /// Version gardée juste avant celle-ci.
    fn previous_update(&self) -> Option<(UpdateManifest, PathBuf)> {
        let now = rank(&self.config.version);
        let kept = self.kept_updates().into_iter();
        let older = kept.filter(|(m, _)| rank(&m.version.0) < now);
        older.max_by_key(|(m, _)| rank(&m.version.0))
    }

    pub fn update_status(&self) -> UpdaterStatus {
        let version = &self.config.version;
        let kept = |(m, _): &(UpdateManifest, PathBuf)| m.version.0 == *version;
        UpdaterStatus {
            version: AppVersion(version.clone()),
            ready: !self.update_keys().is_empty(),
            online: self
                .config
                .updates
                .as_ref()
                .is_some_and(|u| u.url.is_some()),
            found: lock(&self.update).as_ref().map(|f| offer(&f.manifest)),
            previous: self.previous_update().map(|(m, _)| offer(&m)),
            kept: self.kept_updates().iter().any(kept),
        }
    }

    /// Lit une annonce, sur le disque ou sur le site de l'éditeur, et la compare à la version en
    /// service. N'installe rien.
    pub fn check_update(&self, r: &UpdaterCheckRequest) -> Result<UpdaterStatus> {
        let updates = self.config.updates.as_ref().ok_or(NO_KEY)?;
        if updates.keys.is_empty() {
            return Err(NO_KEY);
        }
        let (notice, base) = match r.grant_id {
            Some(id) => {
                let file = self.granted(id, Some(GrantKind::File))?;
                (short(File::open(&file)?)?, Source::File(file))
            }
            None => {
                let url = updates
                    .url
                    .as_deref()
                    .ok_or(Fault::invalid("updates.no_address"))?;
                let at = Address::parse(url).ok_or(Fault::invalid("updates.no_address"))?;
                let reply = ask(updates.web.as_ref(), &at)?;
                (short(reply.body).map_err(|_| NETWORK)?, Source::Site(at))
            }
        };
        let manifest = open(&notice, &updates.keys)?;
        // L'installateur est à côté de son annonce, sous le nom qu'elle signe.
        let from = match base {
            Source::File(file) => {
                let file = file.with_file_name(&manifest.file_name.0);
                let size = fs::metadata(&file).map(|m| m.len());
                if size.ok() != Some(manifest.size_bytes) {
                    return Err(Fault::missing("updates.installer_missing"));
                }
                Source::File(file)
            }
            Source::Site(mut at) => {
                let path = at.target.split('?').next().unwrap_or_default();
                let folder = path.rsplit_once('/').map_or("", |(f, _)| f);
                at.target = format!("{folder}/{}", manifest.file_name.0);
                Source::Site(at)
            }
        };
        let found = Found {
            manifest,
            notice,
            from,
        };
        let (new, now) = (rank(&found.manifest.version.0), rank(&self.config.version));
        if new > now {
            self.accept_sequence(&found)?;
            *lock(&self.update) = Some(found);
        } else {
            *lock(&self.update) = None;
            let chosen = matches!(found.from, Source::File(_));
            if new == now && chosen {
                // Celui de la version en service : le garder permettra d'y revenir.
                self.stage(&found)?;
            } else if chosen {
                return Err(NOT_NEWER);
            }
        }
        Ok(self.update_status())
    }

    /// Une annonce plus ancienne que la dernière acceptée est peut-être rejouée : refusée.
    fn accept_sequence(&self, found: &Found) -> Result<()> {
        let (sequence, print) = (found.manifest.sequence, hex(&Sha256::digest(&found.notice)));
        self.transaction(|db| {
            let sql = "SELECT sequence FROM catalog_seen WHERE kind = 'update'";
            let last: Option<u32> = db.query_row(sql, [], |r| r.get(0)).optional()?;
            if last.is_some_and(|last| sequence < last) {
                return Err(Fault::invalid("updates.outdated"));
            }
            db.execute(
                "INSERT INTO catalog_seen(kind, sequence, sha256, seen_at)
                 VALUES ('update', ?1, ?2, ?3) ON CONFLICT(kind) DO UPDATE
                 SET sequence = ?1, sha256 = ?2, seen_at = ?3",
                (sequence, print, now_ms()),
            )?;
            Ok(())
        })
    }

    /// Copie l'installateur chez nous et vérifie son empreinte. Rend son chemin.
    fn stage(&self, found: &Found) -> Result<PathBuf> {
        let Found { manifest, .. } = found;
        let folder = self.updates_folder().join(&manifest.version.0);
        let place = folder.join(INSTALLER);
        let sound = |path: &Path| {
            let sha256 = manifest.sha256.0.clone();
            let path = path.to_owned();
            Shipped { path, sha256 }.hold().is_some()
        };
        if fs::read(folder.join(NOTICE)).is_ok_and(|n| n == found.notice) && sound(&place) {
            return Ok(place);
        }
        let draft = self
            .updates_folder()
            .join(format!("{}{PARTIAL}", manifest.version.0));
        let clean = |folder: &Path| match fs::remove_dir_all(folder) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(Fault::from(e)),
            _ => Ok(()),
        };
        clean(&draft)?;
        fs::create_dir_all(&draft)?;
        let fill = || -> Result<()> {
            let to = draft.join(INSTALLER);
            match &found.from {
                Source::File(from) => copy_out(from, &to, &manifest.sha256.0)
                    .map_err(|e| if e == Fault::SPACE { e } else { ALTERED })?,
                Source::Site(at) => self.fetch_installer(at, manifest, &to)?,
            }
            fs::write(draft.join(NOTICE), &found.notice)?;
            clean(&folder)?;
            Ok(fs::rename(&draft, &folder)?)
        };
        fill().inspect_err(|_| {
            let _ = fs::remove_dir_all(&draft);
        })?;
        Ok(place)
    }

    fn fetch_installer(&self, at: &Address, m: &UpdateManifest, to: &Path) -> Result<()> {
        let updates = self.config.updates.as_ref().ok_or(NO_KEY)?;
        let mut body = ask(updates.web.as_ref(), at)?.body;
        let mut file = File::create_new(to)?;
        let (mut hash, mut got) = (Sha256::new(), 0);
        let mut piece = vec![0u8; 256 << 10];
        loop {
            if self.stopping() {
                return Err(Fault::CANCELLED);
            }
            let n = body.read(&mut piece).map_err(|_| NETWORK)?;
            if n == 0 {
                break;
            }
            got += n as u64;
            if got > m.size_bytes {
                return Err(ALTERED);
            }
            hash.update(&piece[..n]);
            file.write_all(&piece[..n])?;
        }
        file.sync_all()?;
        if got != m.size_bytes {
            return Err(NETWORK);
        }
        if hex(&hash.finalize()) != m.sha256.0 {
            return Err(ALTERED);
        }
        Ok(())
    }

    /// Installe la version trouvée, ou revient à la précédente. Dans l'ordre : accord, copie
    /// vérifiée de l'installateur, sauvegarde du catalogue, lancement.
    pub fn install_update(&self, r: &UpdaterInstallRequest) -> Result<UpdaterInstallResponse> {
        let found = lock(&self.update).clone();
        let found = found.filter(|f| f.manifest.version == r.version);
        let jobs = self.requested()?;
        let version = &r.version.0;
        let agreed = match &found {
            Some(f) => self.ask(&Question::InstallUpdate {
                version,
                from: &self.config.version,
                bytes: f.manifest.size_bytes,
                host: match &f.from {
                    Source::Site(at) => Some(at.host.as_str()),
                    Source::File(_) => None,
                },
                jobs,
            })?,
            None => {
                let previous = self.previous_update().map(|(m, _)| m);
                let m = previous.filter(|m| m.version == r.version);
                let m = m.ok_or(Fault::missing("updates.unknown"))?;
                // L'ancienne version ne lit pas ce catalogue : il lui faut une copie d'alors.
                let copy = if m.db_schema < SCHEMA {
                    let all = backup::list(&self.folders.backups);
                    let fits = |b: &(tp_protocol::settings::Backup, PathBuf)| {
                        b.0.schema_version <= m.db_schema
                    };
                    let copy = all.into_iter().find(fits);
                    Some(copy.ok_or(Fault::missing("updates.no_copy"))?.0.created_at)
                } else {
                    None
                };
                self.ask(&Question::GoBack {
                    version,
                    from: &self.config.version,
                    copy: copy.as_ref().map(|t| t.0.as_str()),
                    jobs,
                })?
            }
        };
        if !agreed {
            return Ok(UpdaterInstallResponse { started: false });
        }
        let (path, sha256) = match &found {
            Some(f) => (self.stage(f)?, f.manifest.sha256.0.clone()),
            None => {
                let previous = self.previous_update();
                let (m, folder) = previous.ok_or(Fault::missing("updates.unknown"))?;
                (folder.join(INSTALLER), m.sha256.0)
            }
        };
        {
            let _one = lock(&self.saving);
            let (db, folder) = (self.reader()?, &self.folders.backups);
            backup::write(&db, folder, BackupKind::Migration, &self.config.version)?;
        }
        // Tenu ouvert : le programme lancé est exactement celui qui vient d'être relu.
        let installer = Shipped { path, sha256 };
        let held = installer.hold().ok_or(ALTERED)?;
        self.write_log("updater.install", "");
        self.host.install(&installer.path)?;
        drop(held);
        Ok(UpdaterInstallResponse { started: true })
    }

    /// Ne garde que l'installateur en service, celui d'avant et ceux qui attendent. Ce dossier
    /// est à nous seuls.
    pub fn sweep_updates(&self) -> Result<()> {
        let now = rank(&self.config.version);
        let previous = self.previous_update().map(|(_, folder)| folder);
        for entry in fs::read_dir(self.updates_folder()).into_iter().flatten() {
            let path = entry?.path();
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let current = rank(&name).is_some_and(|r| Some(r) >= now);
            if !current && previous.as_ref() != Some(&path) {
                fs::remove_dir_all(&path)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_as_numbers() {
        assert!(rank("0.10.0") > rank("0.9.9"));
        assert!(rank("1.0.0") > rank("0.99.99"));
        assert_eq!(rank("0.9.0"), Some([0, 9, 0]));
        for wrong in ["", "1", "1.2", "1.2.3.4", "1.2.x", "1.2.3-rc1", "-1.0.0"] {
            assert_eq!(rank(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn nothing_is_read_without_a_key() {
        assert_eq!(open(b"{}", &[]).unwrap_err(), NO_KEY);
        assert_eq!(open(b"{}", &["00".repeat(32)]).unwrap_err(), ALTERED);
    }
}
