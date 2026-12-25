//! Ce qu'un service externe doit savoir faire pour être branché (docs 07 et 11).
//!
//! Un adaptateur traduit ; il ne décide pas. L'accord, le budget, la protection des personnes et
//! le contrôle du résultat restent au cœur, les mêmes pour tous.

use std::sync::Arc;
use std::time::Duration;

use tp_protocol::common::{ErrorCode, PixelSize};
use tp_protocol::services::{NetworkPurpose, ProviderPrice};

use super::wire::{Ask, Broken, Limits, Secret, Told};
use crate::Inner;
use crate::fault::{Fault, Result};
use crate::hub::Address;

/// Plus grande image acceptée en retour, en octets.
pub const MOST_RECEIVED: usize = 96 << 20;

pub const GONE: Fault = Fault::new(ErrorCode::Network, "remote.gone_there");
pub const FAILED_THERE: Fault = Fault::new(ErrorCode::Network, "remote.failed_there");
pub const NOT_AN_IMAGE: Fault = Fault::new(ErrorCode::Network, "remote.not_an_image");
const ELSEWHERE: Fault = Fault::new(ErrorCode::Network, "remote.address_refused");

/// Ce que l'écran dit d'un service.
pub struct Card {
    pub id: &'static str,
    pub name: &'static str,
    pub endpoint: &'static str,
    pub model: &'static str,
    /// `None` : le service ne la précise pas.
    pub version: Option<&'static str>,
    /// Sites permis. Commençant par un point : ses sous-domaines, sans la clé.
    pub hosts: &'static [&'static str],
    pub documentation: &'static str,
}

pub struct Quote {
    pub estimate: u64,
    pub most: u64,
}

/// Ce qui part : une image sans aucune information de prise de vue, et un facteur.
pub struct Parcel<'a> {
    pub png: &'a [u8],
    pub factor: f64,
}

/// Sort d'un envoi.
pub enum Sent {
    /// Accepté : numéro donné par le service.
    Accepted(String),
    /// Trop de demandes : rien n'a été accepté. Secondes d'attente demandées.
    Busy(Option<u64>),
    /// Refus certain.
    Refused(Fault),
    /// Rien n'est parti.
    Not(Fault),
    /// Peut-être reçu. Ne pas renvoyer.
    Unsure,
}

pub enum Progress {
    Waiting,
    Ready,
    Failed,
    /// Réponse passagère ou incomprise : redemander plus tard.
    Unclear,
}

pub trait Adapter: Sync {
    fn card(&self) -> Card;
    /// Vérifie la clé et lit le prix, sans envoyer d'image ni rien dépenser.
    fn probe(&self, link: &Link<'_>) -> Result<ProviderPrice>;
    /// `None` : l'unité du service ne permet pas de prévoir.
    fn estimate(&self, price: &ProviderPrice, made: PixelSize) -> Option<Quote>;
    fn submit(&self, link: &Link<'_>, parcel: &Parcel<'_>) -> Sent;
    fn poll(&self, link: &Link<'_>, request: &str) -> Result<Progress>;
    fn fetch_output(&self, link: &Link<'_>, request: &str) -> Result<Vec<u8>>;
    fn cancel(&self, link: &Link<'_>, request: &str) -> Result<()>;
    /// Demandes que le service dit avoir reçues depuis cet instant.
    fn reconcile(&self, link: &Link<'_>, since: i64) -> Result<Vec<String>>;
    /// Montant facturé, si la clé donne le droit de le lire.
    fn cost(&self, link: &Link<'_>, request: &str) -> Result<Option<u64>>;
}

/// Liaison avec un service : sa clé, ses sites, et de quoi s'arrêter.
pub struct Link<'a> {
    pub inner: &'a Inner,
    pub hosts: &'static [&'static str],
    pub key: Arc<Secret>,
    pub stopped: &'a dyn Fn() -> bool,
}

/// Méthode, site, chemin.
type Place = (&'static str, &'static str, String);

impl Link<'_> {
    pub fn exchange(
        &self,
        purpose: NetworkPurpose,
        (method, host, target): Place,
        body: Vec<u8>,
        headers: &[(&'static str, &'static str)],
        most: usize,
    ) -> std::result::Result<Told, Broken> {
        if !self.hosts.contains(&host) {
            return Err(Broken::Never { unsafe_site: true });
        }
        let mut headers: Vec<_> = headers.iter().map(|(n, v)| (*n, (*v).to_owned())).collect();
        headers.push(("Accept", "application/json".into()));
        let ask = Ask {
            method,
            host: host.into(),
            target,
            headers,
            access: Some(("Key", Arc::clone(&self.key))),
            body,
        };
        let limits = self.limits(purpose, most);
        self.inner.exchange(purpose, ask, &limits)
    }

    fn limits(&self, purpose: NetworkPurpose, most: usize) -> Limits<'_> {
        let heavy = matches!(purpose, NetworkPurpose::Send | NetworkPurpose::Receive);
        Limits {
            bytes: most,
            time: Duration::from_secs(if heavy { 600 } else { 60 }),
            stopped: self.stopped,
            enough: None,
        }
    }

    pub fn ask(
        &self,
        purpose: NetworkPurpose,
        place: Place,
        body: Vec<u8>,
        headers: &[(&'static str, &'static str)],
        most: usize,
    ) -> Result<Told> {
        Ok(self.exchange(purpose, place, body, headers, most)?)
    }

    /// Fichier cité par une réponse : seulement sur les sous-domaines permis, et sans la clé.
    pub fn file(&self, url: &str, most: usize) -> Result<Told> {
        let at = Address::parse(url).ok_or(ELSEWHERE)?;
        let known = |h: &&str| h.starts_with('.') && at.host.ends_with(h);
        if !self.hosts.iter().any(known) {
            return Err(ELSEWHERE);
        }
        let ask = Ask {
            method: "GET",
            host: at.host,
            target: at.target,
            headers: vec![("Accept", "image/png".into())],
            access: None,
            body: Vec::new(),
        };
        let limits = self.limits(NetworkPurpose::Receive, most);
        Ok(self.inner.exchange(NetworkPurpose::Receive, ask, &limits)?)
    }
}
