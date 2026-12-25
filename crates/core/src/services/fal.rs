//! fal.ai, seul service branché (ADR-21) : agrandissement par SeedVR2.
//!
//! Écrit d'après la documentation officielle lue le 25 décembre 2026 :
//! - file d'attente : <https://fal.ai/docs/api-reference/inference-api/queue/submit.md>, et ses
//!   pages `status`, `result` et `cancel` ;
//! - prix, demandes passées, montants : <https://fal.ai/docs/platform-apis/v1/models/pricing.md>,
//!   `requests/by-endpoint.md` et `billing-events.md` ;
//! - modèle : <https://fal.ai/models/fal-ai/seedvr/upscale/image/api>.
//!
//! Le service ne propose pas de clé d'unicité à l'envoi : une demande perdue ne se renvoie donc
//! jamais, elle se recherche.

use serde::Deserialize;
use serde_json::{Value, json};
use tp_protocol::common::*;
use tp_protocol::services::*;

use super::adapter::*;
use super::wire::{Broken, NO_ANSWER, Told, from_base64};
use crate::coverage::base64;
use crate::fault::{Fault, Result};
use crate::size::pixels;
use crate::time::{now_ms, text};

const QUEUE: &str = "queue.fal.run";
const PLATFORM: &str = "api.fal.ai";
/// Fichiers rendus par adresse : ce domaine seulement.
const FILES: &str = ".fal.media";
/// Modèle, et sa forme courte pour suivre une demande.
const ENDPOINT: &str = "fal-ai/seedvr/upscale/image";
const APP: &str = "fal-ai/seedvr";
const SMALL: usize = 1 << 20;

pub struct Fal;

#[derive(Deserialize)]
struct Prices {
    prices: Vec<Price>,
}

#[derive(Deserialize)]
struct Price {
    endpoint_id: String,
    unit_price: f64,
    unit: String,
    currency: String,
}

/// Adresse écrite avec les seuls caractères permis dans une question.
fn quoted(text: &str) -> String {
    let safe = |b: u8| b.is_ascii_alphanumeric() || b"-._~".contains(&b);
    let one = |b: u8| match safe(b) {
        true => char::from(b).to_string(),
        false => format!("%{b:02X}"),
    };
    text.bytes().map(one).collect()
}

/// Numéro de demande qui peut entrer dans une adresse.
fn request_id(text: &str) -> Option<String> {
    let plain = text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    ((8..=64).contains(&text.len()) && plain).then(|| text.to_owned())
}

/// Refus certain du service : rien n'a été accepté.
fn refusal(status: u16) -> Fault {
    let key = match status {
        401 => "services.key_refused",
        403 => "services.key_limited",
        404 => "services.model_gone",
        413 => "remote.too_large_there",
        _ => "remote.refused_there",
    };
    Fault::new(ErrorCode::Network, key)
}

fn read<T: for<'a> Deserialize<'a>>(told: &Told) -> Result<T> {
    let nonsense = Fault::new(ErrorCode::Network, "services.answer_unreadable");
    serde_json::from_slice(&told.body).map_err(|_| nonsense)
}

impl Fal {
    fn path(request: &str, rest: &str) -> Result<String> {
        let id = request_id(request).ok_or(NO_ANSWER)?;
        Ok(format!("/{APP}/requests/{id}{rest}"))
    }

    fn platform(link: &Link<'_>, purpose: NetworkPurpose, target: String) -> Result<Told> {
        let told = link.ask(purpose, ("GET", PLATFORM, target), Vec::new(), &[], SMALL)?;
        match told.status {
            200 => Ok(told),
            429 | 500..=599 => Err(Fault::new(ErrorCode::RateLimit, "services.busy")),
            s => Err(refusal(s)),
        }
    }
}

impl Adapter for Fal {
    fn card(&self) -> Card {
        Card {
            id: "fal-ai",
            name: "fal.ai",
            endpoint: ENDPOINT,
            model: "SeedVR2",
            version: None,
            hosts: &[QUEUE, PLATFORM, FILES],
            documentation: "https://fal.ai/models/fal-ai/seedvr/upscale/image/api",
        }
    }

    /// Demander le prix ne coûte rien, n'envoie aucune image, et prouve que la clé est bonne.
    fn probe(&self, link: &Link<'_>) -> Result<ProviderPrice> {
        let target = format!("/v1/models/pricing?endpoint_id={}", quoted(ENDPOINT));
        let source = HttpsUrl(format!("https://{PLATFORM}{target}"));
        let told = Self::platform(link, NetworkPurpose::Price, target)?;
        let found = read::<Prices>(&told)?.prices;
        let found = found.into_iter().find(|p| p.endpoint_id == ENDPOINT);
        let price = found.ok_or(Fault::new(ErrorCode::Network, "services.no_price"))?;
        let sound = price.unit_price.is_finite() && (0.0..1000.0).contains(&price.unit_price);
        let dollars = price.currency.eq_ignore_ascii_case("USD") && sound;
        let unit = price.unit.to_ascii_lowercase();
        let unit = match unit.trim_end_matches('s') {
            // Une autre monnaie ne se convertit pas ici : le coût reste alors inconnu.
            _ if !dollars => PriceUnit::Other,
            "megapixel" => PriceUnit::Megapixel,
            "image" => PriceUnit::Image,
            _ => PriceUnit::Other,
        };
        let shown = format!("{} ({})", price.unit, price.currency);
        let shown: String = shown
            .chars()
            .filter(|c| !c.is_control())
            .take(100)
            .collect();
        Ok(ProviderPrice {
            unit_micros: if sound {
                // Au millionième supérieur, sans l'erreur d'arrondi du calcul.
                (price.unit_price * 1e6 - 1e-6).ceil() as u64
            } else {
                0
            },
            unit,
            unit_name: DisplayText(shown),
            source,
            read_at: text(now_ms()),
        })
    }

    /// Le service compte les mégapixels rendus. Sa documentation ne dit pas s'il arrondit ni s'il
    /// compte aussi l'image reçue : la réserve est le double de l'estimation, un centime au moins.
    fn estimate(&self, price: &ProviderPrice, made: PixelSize) -> Option<Quote> {
        let units = match price.unit {
            PriceUnit::Megapixel => pixels(made).div_ceil(1_000_000),
            PriceUnit::Image => 1,
            PriceUnit::Other => return None,
        };
        let estimate = units.saturating_mul(price.unit_micros);
        Some(Quote {
            estimate,
            most: estimate.saturating_mul(2).max(10_000),
        })
    }

    fn submit(&self, link: &Link<'_>, parcel: &Parcel<'_>) -> Sent {
        let image = format!("data:image/png;base64,{}", base64(parcel.png));
        let input = json!({
            "image_url": image,
            "upscale_mode": "factor",
            "upscale_factor": parcel.factor,
            "output_format": "png",
            // Rendue dans la réponse elle-même, sans fichier public.
            "sync_mode": true,
        });
        let headers = [
            // Le service ne garde ni l'image reçue ni l'image rendue dans son historique.
            ("X-Fal-Store-IO", "0"),
            (
                "X-Fal-Object-Lifecycle-Preference",
                r#"{"expiration_duration_seconds": 3600}"#,
            ),
            ("X-Fal-No-Retry", "1"),
            ("Content-Type", "application/json"),
        ];
        let place = ("POST", QUEUE, format!("/{ENDPOINT}"));
        let body = input.to_string().into_bytes();
        let told = match link.exchange(NetworkPurpose::Send, place, body, &headers, SMALL) {
            Ok(told) => told,
            Err(Broken::Offline) => return Sent::Not(Broken::Offline.into()),
            Err(b @ Broken::Never { .. }) => return Sent::Not(b.into()),
            Err(_) => return Sent::Unsure,
        };
        match told.status {
            200..=202 => {
                let id = read::<Value>(&told).ok();
                let id = id.as_ref().and_then(|v| v["request_id"].as_str());
                id.and_then(request_id).map_or(Sent::Unsure, Sent::Accepted)
            }
            429 => Sent::Busy(told.retry_after),
            400..=499 => Sent::Refused(refusal(told.status)),
            // Le service a pu accepter avant de tomber en panne.
            _ => Sent::Unsure,
        }
    }

    fn poll(&self, link: &Link<'_>, request: &str) -> Result<Progress> {
        let place = ("GET", QUEUE, Self::path(request, "/status")?);
        let told = link.ask(NetworkPurpose::Follow, place, Vec::new(), &[], SMALL)?;
        match told.status {
            200 | 202 => {}
            429 | 500..=599 => return Ok(Progress::Unclear),
            404 => return Err(GONE),
            s => return Err(refusal(s)),
        }
        let said: Value = read(&told)?;
        let failed = said["error"].is_string() || said["error_type"].is_string();
        Ok(match said["status"].as_str() {
            Some("COMPLETED") if failed => Progress::Failed,
            Some("COMPLETED") => Progress::Ready,
            Some("IN_QUEUE" | "IN_PROGRESS") => Progress::Waiting,
            _ => Progress::Unclear,
        })
    }

    fn fetch_output(&self, link: &Link<'_>, request: &str) -> Result<Vec<u8>> {
        #[derive(Deserialize)]
        struct Output {
            image: Image,
        }
        #[derive(Deserialize)]
        struct Image {
            url: String,
        }
        let place = ("GET", QUEUE, Self::path(request, "")?);
        let told = link.ask(
            NetworkPurpose::Receive,
            place,
            Vec::new(),
            &[],
            MOST_RECEIVED / 3 * 4 + SMALL,
        )?;
        match told.status {
            200 => {}
            404 | 410 => return Err(GONE),
            429 | 500 | 502 | 503 => return Err(Fault::new(ErrorCode::RateLimit, "services.busy")),
            _ => return Err(FAILED_THERE),
        }
        let url = read::<Output>(&told)?.image.url;
        drop(told);
        if let Some(data) = url.strip_prefix("data:image/png;base64,") {
            return from_base64(data).ok_or(NOT_AN_IMAGE);
        }
        if url.starts_with("data:") {
            return Err(NOT_AN_IMAGE);
        }
        let told = link.file(&url, MOST_RECEIVED)?;
        if told.status == 200 {
            Ok(told.body)
        } else {
            Err(GONE)
        }
    }

    fn cancel(&self, link: &Link<'_>, request: &str) -> Result<()> {
        let place = ("PUT", QUEUE, Self::path(request, "/cancel")?);
        link.ask(NetworkPurpose::Cancel, place, Vec::new(), &[], SMALL)?;
        Ok(())
    }

    fn reconcile(&self, link: &Link<'_>, since: i64) -> Result<Vec<String>> {
        let target = format!(
            "/v1/models/requests/by-endpoint?endpoint_id={}&start={}&end={}&limit=100",
            quoted(ENDPOINT),
            quoted(&text(since).0),
            quoted(&text(now_ms() + 60_000).0),
        );
        let told = Self::platform(link, NetworkPurpose::Search, target)?;
        let said: Value = read(&told)?;
        let items = said["items"].as_array().ok_or(NO_ANSWER)?;
        let ids = items.iter().filter_map(|i| i["request_id"].as_str());
        Ok(ids.filter_map(request_id).collect())
    }

    fn cost(&self, link: &Link<'_>, request: &str) -> Result<Option<u64>> {
        let id = request_id(request).ok_or(NO_ANSWER)?;
        let target = format!("/v1/models/billing-events?request_id={id}");
        let told = Self::platform(link, NetworkPurpose::Cost, target)?;
        let said: Value = read(&told)?;
        let events = said["billing_events"].as_array().ok_or(NO_ANSWER)?;
        let mine = events.iter().filter(|e| e["request_id"] == id.as_str());
        let nano = mine.map(|e| e["cost_estimate_nano_usd"].as_f64());
        let nano: Option<Vec<f64>> = nano.collect();
        let sum: f64 = nano.iter().flatten().sum();
        let known = nano.is_some_and(|n| !n.is_empty()) && (0.0..1e15).contains(&sum);
        Ok(known.then(|| (sum / 1000.0).ceil() as u64))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cost_is_only_told_when_the_unit_is_understood() {
        let price = |unit| ProviderPrice {
            unit_micros: 1000,
            unit,
            unit_name: DisplayText("megapixels (USD)".into()),
            source: HttpsUrl("https://api.fal.ai/v1/models/pricing".into()),
            read_at: text(0),
        };
        let size = |width, height| PixelSize { width, height };
        let quote = |unit, s| Fal.estimate(&price(unit), s).map(|q| (q.estimate, q.most));
        let big = size(6000, 4001);
        assert_eq!(quote(PriceUnit::Megapixel, big), Some((25_000, 50_000)));
        assert_eq!(quote(PriceUnit::Image, big), Some((1000, 10_000)));
        assert_eq!(quote(PriceUnit::Other, big), None);
    }

    #[test]
    fn what_enters_an_address_is_plain() {
        assert_eq!(quoted("fal-ai/a b"), "fal-ai%2Fa%20b");
        assert!(request_id("019b1d2c-aaaa-bbbb").is_some());
        for bad in ["", "court", "../../v1/keys", "abcdefgh/x", "abcdefgh?x=1"] {
            assert!(request_id(bad).is_none(), "{bad}");
        }
    }
}
