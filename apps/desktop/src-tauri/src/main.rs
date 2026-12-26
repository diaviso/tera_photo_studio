//! Fenêtre de TeraPhoto Studio. Elle ne décide de rien : chaque action passe par le cœur.

#![windows_subsystem = "windows"]

mod host;
mod question;
mod shared;

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::{Arc, Mutex};

use tauri::http::{Request, Response, StatusCode, header};
use tauri::utils::config::Color;
use tauri::webview::{DownloadEvent, NewWindowResponse};
use tauri::{
    AppHandle, DragDropEvent, Emitter, Manager, RunEvent, State, Theme, WebviewWindow,
    WebviewWindowBuilder, WindowEvent, async_runtime, ipc,
};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
use tp_core::{
    Config, Core, Detector, Hub, Internet, Outside, Question, Shipped, SignedCatalog, StartError,
    Updates,
};
use tp_platform::system;

use crate::shared::Shared;

const TITLE: &str = "TeraPhoto Studio";
/// Fichiers livrés à côté de l'application, et leur empreinte.
const ENGINE: [&str; 2] = ["tp-photo-engine.exe", env!("TP_ENGINE_SHA256")];
const RAW: [&str; 2] = ["tp-raw.dll", env!("TP_RAW_SHA256")];
const HEIC: [&str; 2] = ["tp-heic.dll", env!("TP_HEIC_SHA256")];
const FINDER: [&str; 2] = ["tp-ai-engine.exe", env!("TP_FINDER_SHA256")];
const RUNTIME: [&str; 2] = ["onnxruntime.dll", env!("TP_RUNTIME_SHA256")];
/// Bibliothèques de Microsoft dont la précédente a besoin : un PC neuf ne les a pas.
const LIBRARIES: [[&str; 2]; 5] = [
    // Celle qui parle à la puce graphique : la version de Windows peut être trop ancienne.
    ["DirectML.dll", env!("TP_DIRECTML_SHA256")],
    ["msvcp140.dll", env!("TP_MSVCP140_SHA256")],
    ["msvcp140_1.dll", env!("TP_MSVCP140_1_SHA256")],
    ["vcruntime140.dll", env!("TP_VCRUNTIME140_SHA256")],
    ["vcruntime140_1.dll", env!("TP_VCRUNTIME140_1_SHA256")],
];
const MODELS: &str = "modeles";
/// Modèles à installer, choisis et signés par l'éditeur (ADR-18).
const CATALOG: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/catalogue.json"));
const CATALOG_SIGNATURE: &str = env!("TP_CATALOG_SIG");
const CATALOG_KEY: &str = env!("TP_CATALOG_KEY");
/// Clé publique et adresse des mises à jour, données à la construction (ADR-22). Vides : l'écran
/// dit que les mises à jour ne sont pas ouvertes, et aucune connexion n'est possible.
const UPDATE_KEY: &str = env!("TP_UPDATE_KEY");
const UPDATE_URL: &str = env!("TP_UPDATE_URL");

/// Le cœur, absent seulement pendant l'arrêt.
#[derive(Default)]
struct App(Mutex<Option<Arc<Core>>>);

impl App {
    fn core(&self) -> Option<Arc<Core>> {
        self.0.lock().ok()?.clone()
    }
}

async fn call(
    app: State<'_, App>,
    name: &'static str,
    request: String,
) -> Result<ipc::Response, ()> {
    let core = app.core().ok_or(())?;
    let reply = async_runtime::spawn_blocking(move || core.call(name, &request)).await;
    reply.map(ipc::Response::new).map_err(|_| ())
}

/// Une commande de fenêtre par commande du contrat : chacune s'autorise séparément.
macro_rules! commands {
    ($($function:ident = $name:literal),+ $(,)?) => {
        $(#[tauri::command]
        async fn $function(app: State<'_, App>, request: String) -> Result<ipc::Response, ()> {
            call(app, $name, request).await
        })+
        fn handler() -> impl Fn(ipc::Invoke) -> bool + Send + Sync + 'static {
            tauri::generate_handler![connect, appearance, reopen, $($function),+]
        }
        #[cfg(test)]
        const NAMES: &[&str] = &[$($name),+];
    };
}

commands! {
    system_capabilities = "system.capabilities",
    picker_open = "picker.open",
    asset_import = "asset.import",
    asset_list = "asset.list",
    asset_get = "asset.get",
    asset_legend = "asset.legend",
    icc_list = "icc.list",
    icc_import = "icc.import",
    icc_remove = "icc.remove",
    coverage_get = "coverage.get",
    coverage_confirm = "coverage.confirm",
    coverage_search = "coverage.search",
    coverage_zones = "coverage.zones",
    identity_set_mode = "identity.setMode",
    recipe_get = "recipe.get",
    recipe_validate = "recipe.validate",
    recipe_pick_white = "recipe.pickWhite",
    recipe_commit = "recipe.commit",
    recipe_history = "recipe.history",
    recipe_restore = "recipe.restore",
    recipe_label = "recipe.label",
    variant_list = "variant.list",
    variant_create = "variant.create",
    variant_select = "variant.select",
    variant_rename = "variant.rename",
    variant_remove = "variant.remove",
    workflow_list = "workflow.list",
    workflow_validate = "workflow.validate",
    workflow_simulate = "workflow.simulate",
    workflow_save = "workflow.save",
    workflow_delete = "workflow.delete",
    workflow_import = "workflow.import",
    workflow_export = "workflow.export",
    cohort_list = "cohort.list",
    cohort_split = "cohort.split",
    cohort_merge = "cohort.merge",
    cohort_set_reference = "cohort.setReference",
    recipe_suggest = "recipe.suggest",
    recipe_spread = "recipe.spread",
    preset_list = "preset.list",
    preset_apply = "preset.apply",
    preset_save = "preset.save",
    preset_favorite = "preset.favorite",
    preset_delete = "preset.delete",
    preset_import = "preset.import",
    preset_export = "preset.export",
    profile_list = "profile.list",
    profile_import = "profile.import",
    profile_remove = "profile.remove",
    preview_request = "preview.request",
    preview_cancel = "preview.cancel",
    compare_resolve = "compare.resolve",
    batch_plan = "batch.plan",
    batch_start = "batch.start",
    queue_list = "queue.list",
    queue_get = "queue.get",
    queue_cancel = "queue.cancel",
    queue_retry = "queue.retry",
    guard_get = "guard.get",
    guard_review = "guard.review",
    provenance_get = "provenance.get",
    queue_pause = "queue.pause",
    queue_resume = "queue.resume",
    queue_reprioritize = "queue.reprioritize",
    batch_report = "batch.report",
    batch_save_report = "batch.saveReport",
    watermark_list = "watermark.list",
    watermark_save = "watermark.save",
    watermark_import = "watermark.import",
    watermark_remove = "watermark.remove",
    sheet_start = "sheet.start",
    system_benchmark = "system.benchmark",
    provider_list = "provider.list",
    provider_configure = "provider.configure",
    provider_test = "provider.test",
    provider_estimate = "provider.estimate",
    provider_submit = "provider.submit",
    provider_tasks = "provider.tasks",
    provider_reconcile = "provider.reconcile",
    provider_revoke = "provider.revoke",
    provider_log = "provider.log",
    consent_create = "consent.create",
    consent_revoke = "consent.revoke",
    consent_list = "consent.list",
    cost_list = "cost.list",
    extension_list = "extension.list",
    extension_inspect = "extension.inspect",
    extension_install = "extension.install",
    extension_disable = "extension.disable",
    extension_remove = "extension.remove",
    mcp_list = "mcp.list",
    mcp_register = "mcp.register",
    mcp_unregister = "mcp.unregister",
    mcp_discover = "mcp.discover",
    mcp_call = "mcp.call",
    mcp_cancel = "mcp.cancel",
    export_plan = "export.plan",
    export_start = "export.start",
    export_cancel = "export.cancel",
    export_list = "export.list",
    export_reveal = "export.reveal",
    asset_select = "asset.select",
    asset_describe = "asset.describe",
    asset_annotate = "asset.annotate",
    asset_tags = "asset.tags",
    asset_collections = "asset.collections",
    asset_projects = "asset.projects",
    asset_remove = "asset.remove",
    asset_restore = "asset.restore",
    asset_purge = "asset.purge",
    duplicates_dismiss = "duplicates.dismiss",
    asset_relink = "asset.relink",
    asset_analyze = "asset.analyze",
    asset_reveal = "asset.reveal",
    library_overview = "library.overview",
    library_undo = "library.undo",
    project_create = "project.create",
    project_list = "project.list",
    project_update = "project.update",
    project_archive = "project.archive",
    collection_create = "collection.create",
    collection_update = "collection.update",
    collection_remove = "collection.remove",
    duplicates_list = "duplicates.list",
    settings_get = "settings.get",
    settings_update = "settings.update",
    settings_reset = "settings.reset",
    storage_get = "storage.get",
    storage_clear = "storage.clear",
    storage_move = "storage.move",
    backup_create = "backup.create",
    backup_list = "backup.list",
    backup_verify = "backup.verify",
    backup_reveal = "backup.reveal",
    backup_restore = "backup.restore",
    diagnostics_export = "diagnostics.export",
    diagnostics_clear = "diagnostics.clear",
    updater_status = "updater.status",
    updater_check = "updater.check",
    updater_install = "updater.install",
    model_catalog = "model.catalog",
    model_installed = "model.installed",
    model_probe = "model.probe",
    model_install = "model.install",
    model_import = "model.import",
    model_pause = "model.pause",
    model_resume = "model.resume",
    model_cancel = "model.cancel",
    model_remove = "model.remove",
    model_self_test = "model.selfTest",
}

/// La page est prête à recevoir la mémoire partagée des aperçus.
#[tauri::command]
async fn connect(window: WebviewWindow, shared: State<'_, Arc<Shared>>) -> Result<bool, ()> {
    let shared = Arc::clone(&shared);
    let done = async_runtime::spawn_blocking(move || shared.connect(&window));
    done.await.map_err(|_| ())
}

/// Fond de la page dans chaque thème : la barre de titre s'y fond.
const CANVAS: [[u8; 3]; 2] = [[11, 14, 19], [240, 242, 245]];

fn tint(window: &tauri::Window, theme: Theme) {
    if let Ok(handle) = window.hwnd() {
        system::tint_title(
            handle.0 as isize,
            CANVAS[usize::from(theme == Theme::Light)],
        );
    }
}

/// Plus petite page où tout reste lisible et à sa place, en pixels de page.
const SMALLEST: [f64; 2] = [860.0, 500.0];

/// Thème de la fenêtre ; `None` suit celui de Windows. `zoom` : taille du texte et des boutons,
/// autant que la fenêtre le permet.
#[tauri::command]
async fn appearance(window: tauri::Window, dark: Option<bool>, zoom: f64) -> Result<(), ()> {
    if let Some(page) = window.app_handle().get_webview_window("main") {
        let size = page.inner_size().map_err(|_| ())?;
        let size = size.to_logical::<f64>(page.scale_factor().map_err(|_| ())?);
        let fits = (size.width / SMALLEST[0]).min(size.height / SMALLEST[1]);
        page.set_zoom(zoom.min(fits).max(1.0)).map_err(|_| ())?;
    }
    let wanted = dark.map(|d| if d { Theme::Dark } else { Theme::Light });
    window.set_theme(wanted).map_err(|_| ())?;
    tint(&window, window.theme().map_err(|_| ())?);
    Ok(())
}

/// Vignettes : `http://tpthumb.localhost/<photo>`.
fn thumbnail(app: &AppHandle, request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    let id = request.uri().path().trim_start_matches('/');
    let found = app.state::<App>().core().and_then(|c| c.thumbnail(id));
    let status = if found.is_some() {
        StatusCode::OK
    } else {
        StatusCode::NOT_FOUND
    };
    let mut reply = Response::new(found.unwrap_or_default());
    *reply.status_mut() = status;
    let headers = reply.headers_mut();
    let jpeg = header::HeaderValue::from_static("image/jpeg");
    headers.insert(header::CONTENT_TYPE, jpeg);
    let nosniff = header::HeaderValue::from_static("nosniff");
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, nosniff);
    reply
}

fn pick<'a>(french: &'a str, english: &'a str) -> &'a str {
    if system::speaks_french() {
        french
    } else {
        english
    }
}

fn explain(error: StartError) -> &'static str {
    match error {
        StartError::AlreadyOpen => pick(
            "TeraPhoto Studio est déjà ouvert.",
            "TeraPhoto Studio is already open.",
        ),
        StartError::CatalogDamaged => pick(
            "Le catalogue est abîmé. Rien n'a été effacé : vos photos sont intactes à leur \
             emplacement d'origine. Ne supprimez pas le dossier « TeraPhotoStudio » et demandez \
             de l'aide.",
            "The catalogue is damaged. Nothing was deleted: your photos are untouched in their \
             original location. Do not delete the \"TeraPhotoStudio\" folder, and ask for help.",
        ),
        StartError::CatalogTooRecent => pick(
            "Ce catalogue vient d'une version plus récente de TeraPhoto Studio. Installez la \
             dernière version.",
            "This catalogue comes from a newer version of TeraPhoto Studio. Install the latest \
             version.",
        ),
        StartError::Upgrade => pick(
            "La mise à niveau du catalogue n'a pas pu se terminer. L'ancien catalogue est intact. \
             Libérez de la place sur le disque, puis rouvrez l'application.",
            "The catalogue could not be upgraded. The previous one is untouched. Free some disk \
             space, then open the application again.",
        ),
        StartError::Folder => pick(
            "Le dossier de données est inaccessible. Vérifiez la place libre et vos droits.",
            "The data folder cannot be used. Check free space and permissions.",
        ),
        StartError::Sandbox => pick(
            "Windows a refusé de créer l'espace isolé du moteur photo. Par sécurité, \
             l'application ne démarre pas sans lui.",
            "Windows refused to create the photo engine's isolated space. For safety, the \
             application does not start without it.",
        ),
    }
}

/// Ce que l'on dit à l'utilisateur quand l'application ne peut pas s'ouvrir.
fn reason(error: &(dyn std::error::Error + 'static)) -> &'static str {
    let general = || {
        pick(
            "L'application n'a pas pu démarrer.",
            "The application could not start.",
        )
    };
    error
        .downcast_ref::<StartError>()
        .copied()
        .map_or_else(general, explain)
}

/// WebView2 demande de lui-même sa configuration à Microsoft, avec un numéro d'installation.
/// Aucun nom extérieur ne se résout plus. Sa bibliothèque de comptes Microsoft (`OneAuth`) passe
/// à côté de ce blocage : il faut couper ses deux réglages, un seul ne suffit pas. Les trois
/// premiers réglages coupés sont ceux de Tauri, que cette liste remplace.
const BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,\
     msOneAuthWAM,msForceOneAuthWAM \
     --disable-background-networking --no-proxy-server \
     --host-resolver-rules=\"MAP * ~NOTFOUND\"";

/// Dossier de données choisi pour un essai : `--data-dir=<dossier>`.
fn data_override() -> Option<PathBuf> {
    std::env::args().find_map(|a| a.strip_prefix("--data-dir=").map(PathBuf::from))
}

fn data_folder(app: &AppHandle) -> Result<PathBuf, Box<dyn std::error::Error>> {
    Ok(match data_override() {
        Some(folder) => std::path::absolute(folder)?,
        None => app.path().app_local_data_dir()?,
    })
}

/// Où sont les données et les programmes livrés.
fn describe(app: &AppHandle) -> Result<Config, Box<dyn std::error::Error>> {
    let program = std::env::current_exe()?;
    let shipped = |[name, sha256]: [&str; 2]| Shipped {
        path: program.with_file_name(name),
        sha256: sha256.into(),
    };
    let data = data_folder(app)?;
    Ok(Config {
        upscalers: Some(program.with_file_name(MODELS)),
        data,
        worker: shipped(ENGINE),
        raw: Some(shipped(RAW)),
        heic: Some(shipped(HEIC)),
        detector: Some(Detector {
            program: shipped(FINDER),
            runtime: shipped(RUNTIME),
            libraries: LIBRARIES.map(shipped).into(),
            folder: program.with_file_name(MODELS),
            models: tp_core::shipped_models(),
        }),
        updates: Some(Updates {
            keys: Some(UPDATE_KEY.to_owned())
                .filter(|k| !k.is_empty())
                .into_iter()
                .collect(),
            url: Some(UPDATE_URL.to_owned()).filter(|u| !u.is_empty()),
            web: Arc::new(Internet),
        }),
        hub: Some(Hub {
            catalog: SignedCatalog {
                bytes: CATALOG.into(),
                signature: CATALOG_SIGNATURE.into(),
            },
            keys: Some(CATALOG_KEY.to_owned())
                .filter(|k| !k.is_empty())
                .into_iter()
                .collect(),
            web: Arc::new(Internet),
            limit: None,
        }),
        // Présent, mais fermé : l'interrupteur « local uniquement » est actif à l'origine.
        outside: Some(Outside::windows()),
        version: app.package_info().version.to_string(),
        store_limit: None,
    })
}

/// Le catalogue ne s'ouvre pas : propose la dernière sauvegarde lisible. Vrai si l'utilisateur
/// l'accepte et qu'elle attend la prochaine ouverture.
fn rescued(app: &AppHandle, error: &(dyn std::error::Error + 'static)) -> bool {
    let known = error.downcast_ref::<StartError>().copied();
    let too_recent = known == Some(StartError::CatalogTooRecent);
    if !too_recent && known != Some(StartError::CatalogDamaged) {
        return false;
    }
    let Ok(data) = data_folder(app) else {
        return false;
    };
    let Some(copy) = Core::rescue(&data) else {
        return false;
    };
    let question = Question::Rescue {
        too_recent,
        created_at: copy.created_at(),
        photos: copy.photos(),
    };
    host::ask(app, &question, system::speaks_french()) && Core::put_back(&data, &copy).is_ok()
}

fn open_core(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let start = || -> Result<Core, Box<dyn std::error::Error>> {
        let shared = Arc::clone(&app.state::<Arc<Shared>>());
        let host = host::Window::new(app.clone(), shared);
        Ok(Core::start(describe(app)?, Box::new(host))?)
    };
    let core = match start() {
        Err(e) if rescued(app, e.as_ref()) => start()?,
        started => started?,
    };
    let core = Arc::new(core);
    if let Ok(mut slot) = app.state::<App>().0.lock() {
        *slot = Some(core);
    }
    Ok(())
}

/// Arrête le cœur : les travaux en cours reprendront à la prochaine ouverture.
fn close_core(app: &AppHandle) {
    let core = app.state::<App>().0.lock().ok().and_then(|mut c| c.take());
    let Some(core) = core else { return };
    core.stop();
    // Une réponse en cours garde le catalogue ouvert ; elle est courte.
    for _ in 0..100 {
        if Arc::strong_count(&core) == 1 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

/// Rouvre le cœur dans la même fenêtre, après un changement du dossier de travail ou l'accord
/// pour remettre une sauvegarde.
#[tauri::command]
async fn reopen(app: AppHandle) -> Result<(), ()> {
    let run = move || {
        close_core(&app);
        if let Err(e) = open_core(&app) {
            let _ = system::error_box(TITLE, reason(e.as_ref()));
            app.exit(1);
        }
    };
    async_runtime::spawn_blocking(run).await.map_err(|_| ())
}

fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    app.manage(Arc::new(Shared::default()));
    open_core(app.handle())?;
    let window = app
        .config()
        .app
        .windows
        .first()
        .ok_or("fenêtre non décrite")?;
    let mut builder = WebviewWindowBuilder::from_config(app.handle(), window)?
        // La page ne mène nulle part ailleurs qu'à elle-même.
        .on_navigation(|url| url.host_str() == Some("tauri.localhost"))
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .on_download(|_, event| !matches!(event, DownloadEvent::Requested { .. }))
        .additional_browser_args(BROWSER_ARGS)
        .background_color(Color(11, 14, 19, 255))
        .prevent_overflow();
    if data_override().is_some() {
        builder = builder.data_directory(data_folder(app.handle())?.join("webview"));
    }
    builder.build()?;
    if !system::keep_event_window() {
        return Err("fenêtre technique introuvable".into());
    }
    Ok(())
}

/// Fermer pendant un travail : l'utilisateur confirme, et le travail reprendra.
fn confirm_close(window: &tauri::Window) {
    let window = window.clone();
    window
        .dialog()
        .message(pick(
            "Un travail est en cours. Il reprendra à la prochaine ouverture.",
            "Work is in progress. It will resume the next time you open the application.",
        ))
        .title(TITLE)
        .kind(MessageDialogKind::Warning)
        .parent(&window)
        .buttons(MessageDialogButtons::OkCancelCustom(
            pick("Fermer", "Close").into(),
            pick("Continuer", "Keep working").into(),
        ))
        .show(move |close| {
            if close {
                let _ = window.destroy();
            }
        });
}

fn on_window_event(window: &tauri::Window, event: &WindowEvent) {
    let core = || window.state::<App>().core();
    match event {
        WindowEvent::CloseRequested { api, .. } if core().is_some_and(|c| c.requested() > 0) => {
            api.prevent_close();
            confirm_close(window);
        }
        WindowEvent::ThemeChanged(theme) => tint(window, *theme),
        WindowEvent::DragDrop(drop) => {
            let over = matches!(
                drop,
                DragDropEvent::Enter { .. } | DragDropEvent::Over { .. }
            );
            if !matches!(drop, DragDropEvent::Over { .. }) {
                let _ = window.emit("tp:drop", over);
            }
            if let (DragDropEvent::Drop { paths, .. }, Some(core)) = (drop, core()) {
                let paths = paths.clone();
                async_runtime::spawn_blocking(move || core.drop_files(paths));
            }
        }
        _ => {}
    }
}

fn main() -> ExitCode {
    // Appelé par le désinstallateur.
    if std::env::args_os()
        .nth(1)
        .is_some_and(|a| a == "--uninstall")
    {
        Core::uninstall();
        // La case « Supprimer les données de l'application » est cochée.
        let erase = std::env::args_os().nth(2).is_some_and(|a| a == "--effacer");
        if let (true, Some(local)) = (erase, std::env::var_os("LOCALAPPDATA")) {
            Core::forget(&PathBuf::from(local).join("TeraPhotoStudio"));
            // Les clés des services externes, gardées par Windows.
            let _ = tp_platform::secret::forget_all("");
        }
        return ExitCode::SUCCESS;
    }
    let built = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(App::default())
        .register_uri_scheme_protocol("tpthumb", |context, request| {
            thumbnail(context.app_handle(), &request)
        })
        .invoke_handler(handler())
        .on_window_event(on_window_event)
        .setup(|app| {
            let done = setup(app);
            if let Err(e) = done {
                let known = e.downcast_ref::<StartError>().copied();
                if known == Some(StartError::AlreadyOpen) && system::focus_window(TITLE) {
                    std::process::exit(0);
                }
                let _ = system::error_box(TITLE, reason(e.as_ref()));
                std::process::exit(1);
            }
            Ok(())
        })
        .build(tauri::generate_context!());
    let app = match built {
        Ok(app) => app,
        Err(_) => {
            let message = pick(
                "Le composant Windows « WebView2 » manque ou est trop ancien.",
                "The Windows component \"WebView2\" is missing or too old.",
            );
            let _ = system::error_box(TITLE, message);
            return ExitCode::FAILURE;
        }
    };
    app.run(|app, event| {
        if let RunEvent::Exit = event {
            close_core(app);
        }
    });
    ExitCode::SUCCESS
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// Un catalogue refusé par nos propres règles ne servirait à personne.
    #[test]
    fn the_shipped_catalogue_follows_our_rules() {
        let found = tp_core::catalogue::read(CATALOG).unwrap();
        assert!(!found.models.is_empty());
        if !CATALOG_SIGNATURE.is_empty() {
            let signed = SignedCatalog {
                bytes: CATALOG.into(),
                signature: CATALOG_SIGNATURE.into(),
            };
            tp_core::catalogue::open(&signed, &[CATALOG_KEY.into()]).unwrap();
        }
    }

    /// Une commande du contrat oubliée ici serait un bouton sans effet.
    #[test]
    fn every_command_of_the_contract_is_wired_and_allowed() {
        let samples = include_str!("../../../../contracts/samples/commands.json");
        let samples: serde_json::Value = serde_json::from_str(samples).unwrap();
        let mut wired = NAMES.to_vec();
        wired.sort_unstable();
        let mut expected: Vec<_> = samples.as_object().unwrap().keys().collect();
        expected.sort_unstable();
        assert_eq!(wired, expected);

        let allowed: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/main.json")).unwrap();
        let permissions = allowed["permissions"].as_array().unwrap();
        for name in NAMES {
            // `recipe.pickWhite` s'autorise par `allow-recipe-pick-white`.
            let mut wanted = String::from("allow-");
            for c in name.chars() {
                match c {
                    '.' => wanted.push('-'),
                    c if c.is_ascii_uppercase() => wanted.extend(['-', c.to_ascii_lowercase()]),
                    c => wanted.push(c),
                }
            }
            assert!(permissions.iter().any(|p| *p == *wanted), "{wanted}");
        }
        // Rien d'autre que ces commandes, la connexion, le thème, la réouverture et l'écoute.
        assert_eq!(permissions.len(), NAMES.len() + 5);
    }
}
