//! Entrée unique de la fenêtre dans le cœur : contrôle, exécution, enveloppe.

use std::thread;

use rusqlite::OptionalExtension;
use serde::Serialize;
use tp_platform::system;
use tp_protocol::commands::*;
use tp_protocol::common::*;
use tp_protocol::{Contract, decode};

use crate::Inner;
use crate::db::{Word, word};
use crate::fault::{Fault, Result};
use crate::jobs;
use crate::time::text;

fn read<T: Contract>(request: &str) -> Result<T> {
    decode(request).map_err(|_| Fault::invalid("errors.invalid_request"))
}

/// Curseur : rang du dernier élément rendu.
pub fn position(cursor: Option<&Cursor>) -> Result<i64> {
    cursor.map_or(Ok(i64::MAX), |c| {
        c.0.parse()
            .map_err(|_| Fault::invalid("errors.invalid_request"))
    })
}

pub fn next<T>(rows: &[(i64, T)], limit: u32) -> Option<Cursor> {
    let full = rows.len() == limit as usize;
    rows.last()
        .filter(|_| full)
        .map(|r| Cursor(r.0.to_string()))
}

const ASSET: &str = "SELECT a.seq, a.id, a.media_type, a.width, a.height, a.size_bytes,
    a.imported_at, coalesce((SELECT file_name FROM asset_locations l
    WHERE l.asset_id = a.id ORDER BY l.seq LIMIT 1), '?'), a.content_sha256, a.orientation,
    a.bit_depth, a.icc_name, a.has_alpha, a.has_gps, a.current_revision_id,
    m.width, m.height FROM assets a LEFT JOIN artifacts m ON m.id = (SELECT j.artifact_id
    FROM jobs j WHERE j.asset_id = a.id AND j.state = 'completed' AND j.artifact_id IS NOT NULL
    ORDER BY j.seq DESC LIMIT 1)";

fn detail(r: &rusqlite::Row<'_>) -> rusqlite::Result<(i64, AssetDetail)> {
    let depth: u32 = r.get(10)?;
    let summary = AssetSummary {
        asset_id: r.get::<_, Word<_>>(1)?.0,
        file_name: DisplayText(r.get(7)?),
        media_type: MediaType(r.get(2)?),
        size: PixelSize {
            width: r.get(3)?,
            height: r.get(4)?,
        },
        file_bytes: r.get(5)?,
        imported_at: text(r.get(6)?),
        status: AssetStatus::Missing,
        coverage: CoverageState::Uncertain,
        enlarged_to: match (r.get(15)?, r.get(16)?) {
            (Some(width), Some(height)) => Some(PixelSize { width, height }),
            _ => None,
        },
    };
    let detail = AssetDetail {
        summary,
        sha256: Sha256Hex(r.get(8)?),
        exif_orientation: r.get(9)?,
        bit_depth: BitDepth::try_from(depth).unwrap_or(BitDepth::Eight),
        icc_name: r.get::<_, Option<String>>(11)?.map(DisplayText),
        has_alpha: r.get(12)?,
        has_gps: r.get(13)?,
        current_revision_id: Some(r.get::<_, Word<_>>(14)?.0),
        identity_mode: IdentityMode::Strict,
    };
    Ok((r.get(0)?, detail))
}

impl Inner {
    pub fn call(&self, name: &str, request: &str) -> String {
        let correlation_id = CorrelationId::random();
        let done = self.dispatch(name, request).map(|data| ApiSuccess {
            protocol_version: ProtocolV1,
            correlation_id,
            ok: True,
            data,
        });
        let text = match done {
            Ok(success) => serde_json::to_string(&success),
            Err(fault) => {
                self.write_log(name, fault.key);
                serde_json::to_string(&ApiFailure {
                    protocol_version: ProtocolV1,
                    correlation_id,
                    ok: False,
                    error: fault.api(),
                })
            }
        };
        text.unwrap_or_default()
    }

    fn dispatch(&self, name: &str, q: &str) -> Result<serde_json::Value> {
        fn out<T: Serialize>(value: T) -> Result<serde_json::Value> {
            Ok(serde_json::to_value(value)?)
        }
        match name {
            "system.capabilities" => read::<Empty>(q).and_then(|_| out(self.capabilities()?)),
            "picker.open" => out(self.pick(&read(q)?)?),
            "asset.import" => {
                let r: AssetImportRequest = read(q)?;
                let paths = r.grant_ids.iter().map(|g| self.granted(*g, None));
                let paths = paths.collect::<Result<_>>()?;
                out(self.plan_import(paths, r.recursive)?)
            }
            "asset.list" => out(self.list_assets(&read(q)?)?),
            "asset.get" => out(self.asset(&read(q)?)?),
            "coverage.get" => {
                let r: CoverageGetRequest = read(q)?;
                let item = |asset_id| {
                    self.asset_size(asset_id)?;
                    Ok(CoverageItem {
                        asset_id,
                        state: CoverageState::Uncertain,
                        confirmed_at: None,
                    })
                };
                let items = r.asset_ids.into_iter().map(item).collect::<Result<_>>()?;
                out(CoverageGetResponse { items })
            }
            "recipe.commit" => out(self.commit_recipe(&read(q)?)?),
            "preview.request" => out(self.request_preview(read(q)?)?),
            "preview.cancel" => {
                let r: PreviewCancelRequest = read(q)?;
                out(self.cancel_preview(r.preview_id))
            }
            "compare.resolve" => {
                let r: CompareResolveRequest = read(q)?;
                out(self.compare(r.asset_id, &r.artifact_ids)?)
            }
            "batch.plan" => out(self.plan_batch(&read(q)?)?),
            "batch.start" => out(self.start_batch(&read(q)?)?),
            "queue.list" => out(self.list_jobs(&read(q)?)?),
            "queue.get" => {
                let r: QueueGetRequest = read(q)?;
                out(self.db(|db| jobs::read(db, r.job_id))?)
            }
            "queue.cancel" => {
                let r: QueueChangeRequest = read(q)?;
                out(self.cancel(r.job_id, r.expected_version)?)
            }
            "queue.retry" => {
                let r: QueueChangeRequest = read(q)?;
                out(self.retry(r.job_id, r.expected_version)?)
            }
            "guard.get" => out(self.guard_report(&read(q)?)?),
            "export.plan" => out(self.plan_export(&read(q)?)?),
            "export.start" => out(self.start_export(&read(q)?)?),
            "export.cancel" => {
                let r: ExportCancelRequest = read(q)?;
                out(self.cancel_export(r.export_id)?)
            }
            "export.list" => out(self.list_exports(&read(q)?)?),
            "export.reveal" => {
                let r: ExportRevealRequest = read(q)?;
                out(self.reveal_export(r.export_id)?)
            }
            _ => Err(Fault::invalid("errors.invalid_request")),
        }
    }

    fn capabilities(&self) -> Result<Capabilities> {
        let format = |media: &str, ready: bool| FormatSupport {
            media_type: MediaType(media.into()),
            read: ready,
            write: ready,
            reason_key: (!ready).then(|| MessageKey("formats.later".into())),
        };
        let (os_name, os_build) = system::windows_version();
        let gpus = system::gpus().into_iter().map(|g| Gpu {
            name: crate::names::display(&g.name),
            vendor: match g.vendor {
                0x10de => GpuVendor::Nvidia,
                0x8086 => GpuVendor::Intel,
                0x1002 | 0x1022 => GpuVendor::Amd,
                _ => GpuVendor::Other,
            },
            vram_bytes: (g.memory > 0).then_some(g.memory),
        });
        Ok(Capabilities {
            app_version: DisplayText(self.config.version.clone()),
            protocol_version: ProtocolV1,
            os_name: DisplayText(os_name),
            os_build: DisplayText(os_build),
            locale: if system::speaks_french() { "fr" } else { "en" }.into(),
            cpu_name: DisplayText(system::cpu_name().unwrap_or_else(|| "?".into())),
            cpu_threads: thread::available_parallelism().map_or(1, |n| n.get() as u32),
            ram_bytes: system::memory(),
            free_disk_bytes: tp_platform::files::free_space(&self.folders.data)?,
            gpus: gpus.collect(),
            formats: vec![
                format("image/jpeg", true),
                format("image/png", true),
                format("image/tiff", false),
                format("image/webp", false),
                format("image/heic", false),
                format("image/x-raw", false),
            ],
        })
    }

    fn pick(&self, r: &PickerOpenRequest) -> Result<PickerOpenResponse> {
        let paths = self.host.pick(r.purpose, r.multiple);
        if paths.len() > 10_000 {
            return Err(Fault::invalid("errors.too_many_files"));
        }
        let grants = paths.into_iter().map(|path| {
            let name = path.file_name().unwrap_or(path.as_os_str());
            let display_name = crate::names::display(&name.to_string_lossy());
            let (grant_id, expires, kind) = self.grant_choice(path);
            Grant {
                grant_id,
                kind,
                display_name,
                expires_at: text(expires),
            }
        });
        Ok(PickerOpenResponse {
            grants: grants.collect(),
        })
    }

    fn list_assets(&self, r: &AssetListRequest) -> Result<AssetListResponse> {
        if r.project_id.is_some() {
            return Err(Fault::invalid("errors.not_delivered"));
        }
        let before = position(r.cursor.as_ref())?;
        let sql = format!("{ASSET} WHERE a.seq < ?1 ORDER BY a.seq DESC LIMIT ?2");
        let (rows, total) = self.db(|db| {
            let mut q = db.prepare(&sql)?;
            let rows = q.query_map((before, r.limit), detail)?;
            let total = db.query_row("SELECT count(*) FROM assets", [], |r| r.get(0))?;
            Ok((rows.collect::<rusqlite::Result<Vec<_>>>()?, total))
        })?;
        let next_cursor = next(&rows, r.limit);
        let items = rows.into_iter().map(|(_, d)| {
            let mut s = d.summary;
            s.status = self.source_status(s.asset_id)?;
            Ok(s)
        });
        Ok(AssetListResponse {
            items: items.collect::<Result<_>>()?,
            next_cursor,
            total,
        })
    }

    fn asset(&self, r: &AssetGetRequest) -> Result<AssetDetail> {
        let sql = format!("{ASSET} WHERE a.id = ?1");
        let mut found = self.db(|db| {
            let row = db.query_row(&sql, [word(&r.asset_id)], detail).optional()?;
            Ok(row.ok_or(Fault::missing("errors.photo_unknown"))?.1)
        })?;
        found.summary.status = self.source_status(r.asset_id)?;
        Ok(found)
    }

    fn list_jobs(&self, r: &QueueListRequest) -> Result<QueueListResponse> {
        let before = position(r.cursor.as_ref())?;
        // Des mots du contrat, jamais un texte libre.
        let states: Vec<String> = r.states.iter().map(|s| format!("'{}'", word(s))).collect();
        let filter = if states.is_empty() {
            String::new()
        } else {
            format!("AND j.state IN ({})", states.join(", "))
        };
        let sql = format!(
            "{} WHERE j.seq < ?1 AND (?2 IS NULL OR j.batch_id = ?2)
             AND (?3 IS NULL OR j.asset_id = ?3) {filter} ORDER BY j.seq DESC LIMIT ?4",
            jobs::SUMMARY
        );
        let (batch, asset) = (r.batch_id.map(|b| word(&b)), r.asset_id.map(|a| word(&a)));
        let rows = self.db(|db| {
            let mut q = db.prepare(&sql)?;
            let rows = q.query_map((before, batch, asset, r.limit), jobs::summary)?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        })?;
        Ok(QueueListResponse {
            next_cursor: next(&rows, r.limit),
            items: rows.into_iter().map(|r| r.1).collect(),
        })
    }
}
