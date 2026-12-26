//! Entrée unique de la fenêtre dans le cœur : contrôle, exécution, enveloppe.

use std::thread;

use serde::Serialize;
use tp_heif::Missing;
use tp_platform::system;
use tp_protocol::commands::*;
use tp_protocol::common::*;
use tp_protocol::library::*;
use tp_protocol::{Contract, decode};

use crate::Inner;
use crate::db::word;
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
                out(self.plan_import(paths, r.recursive, r.project_id)?)
            }
            "asset.list" => out(self.list_assets(&read(q)?)?),
            "asset.get" => out(self.asset(&read(q)?)?),
            "asset.legend" => out(self.legend(&read(q)?)?),
            "asset.select" => out(self.select_assets(&read(q)?)?),
            "asset.describe" => out(self.describe(&read(q)?)?),
            "asset.annotate" => out(self.annotate(&read(q)?)?),
            "asset.tags" => out(self.tag_assets(&read(q)?)?),
            "asset.collections" => out(self.put_in_collection(&read(q)?)?),
            "asset.projects" => out(self.put_in_project(&read(q)?)?),
            "asset.remove" => out(self.remove_assets(&read(q)?, true)?),
            "asset.restore" => out(self.remove_assets(&read(q)?, false)?),
            "asset.purge" => out(self.purge_assets(&read(q)?)?),
            "asset.relink" => {
                let r: AssetRelinkRequest = read(q)?;
                let folder = |g: &GrantId| self.granted(*g, Some(GrantKind::Folder));
                let folders = r.grant_ids.iter().map(folder).collect::<Result<_>>()?;
                out(self.plan_relink(folders, r.asset_ids)?)
            }
            "asset.analyze" => {
                let r: AssetAnalyzeRequest = read(q)?;
                out(self.plan_analysis(r.asset_ids)?)
            }
            "asset.reveal" => {
                let r: AssetGetRequest = read(q)?;
                out(self.reveal_asset(r.asset_id)?)
            }
            "library.overview" => out(self.overview(&read(q)?)?),
            "library.undo" => out(self.undo_change(&read(q)?)?),
            "project.create" => out(self.create_project(&read(q)?)?),
            "project.list" => out(self.list_projects(&read(q)?)?),
            "project.update" => out(self.update_project(&read(q)?)?),
            "project.archive" => out(self.archive_project(&read(q)?)?),
            "collection.create" => out(self.create_collection(&read(q)?)?),
            "collection.update" => out(self.update_collection(&read(q)?)?),
            "collection.remove" => out(self.remove_collection(&read(q)?)?),
            "duplicates.list" => out(self.list_duplicates(&read(q)?)?),
            "duplicates.dismiss" => out(self.dismiss_duplicates(&read(q)?)?),
            "settings.get" => {
                read::<Empty>(q)?;
                out(crate::lock(&self.settings).clone())
            }
            "settings.update" => out(self.update_settings(read(q)?)?),
            "settings.reset" => out(self.reset_settings(&read(q)?)?),
            "storage.get" => read::<Empty>(q).and_then(|_| out(self.storage()?)),
            "storage.move" => out(self.move_storage(&read(q)?)?),
            "storage.clear" => read::<Empty>(q).and_then(|_| out(self.clear_storage()?)),
            "backup.create" => out(self.create_backup(&read(q)?)?),
            "backup.list" => read::<Empty>(q).and_then(|_| out(self.list_backups())),
            "backup.verify" => out(self.verify_backup(&read(q)?)?),
            "backup.reveal" => out(self.reveal_backup(&read(q)?)?),
            "backup.restore" => out(self.restore_backup(&read(q)?)?),
            "diagnostics.export" => out(self.export_diagnostic(&read(q)?)?),
            "diagnostics.clear" => read::<Empty>(q).and_then(|_| out(self.clear_diagnostic()?)),
            "updater.status" => read::<Empty>(q).and_then(|_| out(self.update_status())),
            "updater.check" => out(self.check_update(&read(q)?)?),
            "updater.install" => out(self.install_update(&read(q)?)?),
            "coverage.get" => {
                let r: CoverageGetRequest = read(q)?;
                let items = self.coverage(&r.asset_ids)?;
                out(CoverageGetResponse { items })
            }
            "coverage.search" => out(self.search_people(&read(q)?)?),
            "coverage.zones" => {
                let r: AssetGetRequest = read(q)?;
                out(self.coverage_zones(r.asset_id)?)
            }
            "coverage.confirm" => out(self.confirm_coverage(&read(q)?)?),
            "recipe.get" => out(self.open_recipe(&read(q)?)?),
            "recipe.validate" => out(self.validate_recipe(&read(q)?)?),
            "recipe.history" => out(self.recipe_history(&read(q)?)?),
            "recipe.restore" => out(self.restore_recipe(&read(q)?)?),
            "recipe.label" => out(self.label_step(&read(q)?)?),
            "variant.list" => out(self.list_variants(&read(q)?)?),
            "variant.create" => out(self.create_variant(&read(q)?)?),
            "variant.select" => out(self.select_variant(&read(q)?)?),
            "variant.rename" => out(self.rename_variant(&read(q)?)?),
            "variant.remove" => out(self.remove_variant(&read(q)?)?),
            "workflow.list" => read::<Empty>(q).and_then(|_| out(self.list_workflows()?)),
            "workflow.validate" => out(self.validate_workflow(&read(q)?)?),
            "workflow.simulate" => out(self.simulate_workflow(&read(q)?)?),
            "workflow.save" => out(self.save_workflow(&read(q)?)?),
            "workflow.delete" => out(self.delete_workflow(&read(q)?)?),
            "workflow.import" => out(self.import_workflows(&read(q)?)?),
            "workflow.export" => out(self.export_workflow(&read(q)?)?),
            "cohort.list" => out(self.list_cohorts(&read(q)?)?),
            "cohort.split" => out(self.split_cohort(&read(q)?)?),
            "cohort.merge" => out(self.merge_cohorts(&read(q)?)?),
            "cohort.setReference" => out(self.set_cohort_reference(&read(q)?)?),
            "recipe.suggest" => out(self.suggest(&read(q)?)?),
            "recipe.spread" => out(self.spread(&read(q)?)?),
            "preset.list" => read::<Empty>(q).and_then(|_| out(self.list_presets()?)),
            "preset.apply" => out(self.apply_preset(&read(q)?)?),
            "preset.save" => out(self.save_preset(&read(q)?)?),
            "preset.favorite" => out(self.mark_preset(&read(q)?)?),
            "preset.delete" => out(self.delete_preset(&read(q)?)?),
            "preset.import" => out(self.import_presets(&read(q)?)?),
            "preset.export" => out(self.export_preset(&read(q)?)?),
            "profile.list" => read::<Empty>(q).and_then(|_| out(self.list_profiles()?)),
            "profile.import" => out(self.import_profiles(&read(q)?)?),
            "profile.remove" => out(self.remove_profile(&read(q)?)?),
            "icc.list" => read::<Empty>(q).and_then(|_| out(self.list_icc()?)),
            "icc.import" => out(self.import_icc(&read(q)?)?),
            "icc.remove" => out(self.remove_icc(&read(q)?)?),
            "recipe.pickWhite" => out(self.pick_white(&read(q)?)?),
            "recipe.commit" => out(self.commit_recipe(&read(q)?)?),
            "identity.setMode" => out(self.set_mode(&read(q)?)?),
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
            "queue.pause" => out(self.pause(&read(q)?)?),
            "queue.resume" => out(self.resume(&read(q)?)?),
            "queue.reprioritize" => out(self.reprioritize(&read(q)?)?),
            "queue.cancel" => {
                let r: QueueChangeRequest = read(q)?;
                out(self.cancel(r.job_id, r.expected_version)?)
            }
            "queue.retry" => {
                let r: QueueChangeRequest = read(q)?;
                out(self.retry(r.job_id, r.expected_version)?)
            }
            "guard.get" => out(self.guard_report(&read(q)?)?),
            "guard.review" => out(self.review_guard(&read(q)?)?),
            "provenance.get" => out(self.provenance(&read(q)?)?),
            "watermark.list" => read::<Empty>(q).and_then(|_| out(self.list_watermarks()?)),
            "watermark.save" => out(self.save_watermark(&read(q)?)?),
            "watermark.import" => out(self.import_watermark(&read(q)?)?),
            "watermark.remove" => out(self.remove_watermark(&read(q)?)?),
            "batch.report" => out(self.batch_report(&read(q)?)?),
            "batch.saveReport" => out(self.save_batch_report(&read(q)?)?),
            "sheet.start" => out(self.start_sheet(&read(q)?)?),
            "system.benchmark" => out(self.start_benchmark(&read(q)?)?),
            "provider.list" => read::<Empty>(q).and_then(|_| out(self.list_providers()?)),
            "provider.configure" => out(self.configure_provider(&read(q)?)?),
            "provider.test" => out(self.test_provider(&read(q)?)?),
            "provider.estimate" => out(self.estimate_provider(&read(q)?)?),
            "provider.submit" => out(self.submit_provider(&read(q)?)?),
            "provider.tasks" => out(self.list_remote(&read(q)?)?),
            "provider.reconcile" => out(self.reconcile(&read(q)?)?),
            "provider.revoke" => out(self.revoke_provider(&read(q)?)?),
            "provider.log" => read::<Empty>(q).and_then(|_| out(self.network_log()?)),
            "consent.create" => out(self.create_consent(&read(q)?)?),
            "consent.revoke" => out(self.revoke_consent(&read(q)?)?),
            "consent.list" => read::<Empty>(q).and_then(|_| out(self.list_consents()?)),
            "cost.list" => out(self.list_costs(&read(q)?)?),
            "extension.list" => read::<Empty>(q).and_then(|_| out(self.list_extensions()?)),
            "extension.inspect" => out(self.inspect_extension(&read(q)?)?),
            "extension.install" => out(self.install_extension(&read(q)?)?),
            "extension.disable" => out(self.disable_extension(&read(q)?)?),
            "extension.remove" => out(self.remove_extension(&read(q)?)?),
            "mcp.list" => read::<Empty>(q).and_then(|_| out(self.list_servers()?)),
            "mcp.register" => out(self.register_server(&read(q)?)?),
            "mcp.unregister" => out(self.unregister_server(&read(q)?)?),
            "mcp.discover" => out(self.discover_tools(&read(q)?)?),
            "mcp.call" => out(self.call_tool(&read(q)?)?),
            "mcp.cancel" => out(self.cancel_tool(&read(q)?)?),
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
            "model.catalog" => read::<Empty>(q).and_then(|_| out(self.list_catalog()?)),
            "model.installed" => read::<Empty>(q).and_then(|_| out(self.list_installed()?)),
            "model.probe" => out(self.probe_model(&read(q)?)?),
            "model.install" => out(self.install_model(&read(q)?)?),
            "model.import" => out(self.import_model(&read(q)?)?),
            "model.pause" => out(self.pause_model(&read(q)?)?),
            "model.resume" => out(self.resume_model(&read(q)?)?),
            "model.cancel" => out(self.cancel_model(&read(q)?)?),
            "model.remove" => out(self.remove_model(&read(q)?)?),
            "model.selfTest" => out(self.self_test_model(&read(q)?)?),
            _ => Err(Fault::invalid("errors.invalid_request")),
        }
    }

    fn capabilities(&self) -> Result<Capabilities> {
        let format = |media: &str, read: bool, write: bool, why: &str| FormatSupport {
            media_type: MediaType(media.into()),
            read,
            write,
            reason_key: (!why.is_empty()).then(|| MessageKey(why.into())),
        };
        let raw = self.launcher.reads_raw();
        let no_raw = if raw { "" } else { "files.raw_absent" };
        // Les textes sont ceux de l'import : ils disent quoi installer.
        let no_heic = match tp_heif::support() {
            Ok(()) => "",
            Err(Missing::Media) => "files.heic_media",
            Err(Missing::Image) => "files.heic_image",
            Err(Missing::Video) => "files.heic_video",
            Err(Missing::Both) => "files.heic_both",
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
                format("image/jpeg", true, true, ""),
                format("image/png", true, true, ""),
                format("image/tiff", true, true, ""),
                format("image/webp", true, true, ""),
                format("image/x-raw", raw, false, no_raw),
                format("image/heic", no_heic.is_empty(), false, no_heic),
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
