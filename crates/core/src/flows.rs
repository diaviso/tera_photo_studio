//! Enchaînements : des étapes connues, contrôlées, essayées photo par photo avant d'être
//! lancées (doc 09). Le graphe est libre ; ce que l'application sait calculer a une forme :
//! ouvrir, corriger, mettre à la taille, comparer, contrôler, écrire.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{ErrorKind, Read, Write};
use std::path::Path;
use std::sync::OnceLock;

use rusqlite::{Connection, OptionalExtension};
use serde_json::{Value, json};
use tp_protocol::adjustments::Adjustments;
use tp_protocol::commands::GrantKind;
use tp_protocol::common::*;
use tp_protocol::decode;
use tp_protocol::flow::*;
use tp_protocol::identity::PolicyAction;
use tp_protocol::workflow::*;

use crate::Inner;
use crate::db::word;
use crate::enhance::DOCUMENTARY;
use crate::fault::{Fault, Result};
use crate::flow_run::detail;
use crate::jobs::{empty_report, reject};
use crate::names;
use crate::policy::Rules;
use crate::presets::{find, worn};
use crate::recipe::{current_revision, recipe_of, shown};
use crate::size::{pixels, target, work_bytes};
use crate::suggest::{Measured, measured};
use crate::time::now_ms;
use crate::upscale::digest;

const EXTENSION: &str = "teraflow";
pub const MAX_FILE: usize = 512 << 10;
const MAX_PERSONAL: u32 = 200;
const READS_UP_TO: u32 = 1;

const UNKNOWN: Fault = Fault::missing("errors.workflow_unknown");
const NOT_ONE: Fault = Fault::invalid("files.not_a_workflow");

/// Ce que l'application sait faire d'un graphe : une seule image, de l'ouverture au contrôle.
pub struct Chain<'a> {
    /// Corrections, dans l'ordre.
    pub steps: Vec<&'a Node>,
    pub resample: Option<ResampleNodeParams>,
    pub enhance: Option<(&'a NodeId, EnhanceParams)>,
    pub exports: Vec<&'a Slug>,
}

fn end(p: &PortRef) -> (&str, &str) {
    p.0.split_once('.').unwrap_or((&p.0, ""))
}

fn issue(fault: GraphFault, node: &NodeId) -> GraphIssue {
    GraphIssue {
        fault,
        node: Some(node.clone()),
        edge: None,
        port: None,
    }
}

/// Lit la chaîne d'un graphe déjà contrôlé, ou dit quelles étapes n'y trouvent pas leur place.
pub fn chain(w: &Workflow) -> std::result::Result<Chain<'_>, Vec<GraphIssue>> {
    let nodes: HashMap<&str, &Node> = w.nodes.iter().map(|n| (n.id().0.as_str(), n)).collect();
    let from = |node: &Node, port: &str| -> Option<&Node> {
        let wanted = (node.id().0.as_str(), port);
        let edge = w.edges.iter().find(|e| end(&e.to) == wanted)?;
        nodes.get(end(&edge.from).0).copied()
    };
    let mut wrong = Vec::new();
    let of = |k: NodeKind| w.nodes.iter().filter(move |n| n.kind() == k);
    let checks: Vec<&Node> = of(NodeKind::Qc).collect();
    let Some(qc) = checks.first().copied() else {
        return Err(vec![GraphIssue {
            fault: GraphFault::NoControl,
            node: None,
            edge: None,
            port: None,
        }]);
    };
    wrong.extend(
        checks[1..]
            .iter()
            .map(|n| issue(GraphFault::Several, n.id())),
    );

    let mut used: HashSet<&str> = HashSet::from([qc.id().0.as_str()]);
    let mut out = Chain {
        steps: Vec::new(),
        resample: None,
        enhance: None,
        exports: Vec::new(),
    };
    let mut at = from(qc, "image");
    let reference = from(qc, "reference").map(Node::id);
    // Fin de la chaîne : comparaison d'un candidat avec sa référence.
    if let Some(node @ Node::Compose { .. }) = at {
        used.insert(&node.id().0);
        let (base, candidate) = (from(node, "reference"), from(node, "candidate"));
        match (base, candidate) {
            (
                Some(base @ Node::Resample { params: size, .. }),
                Some(ai @ Node::ModelEnhance { params, .. }),
            ) => {
                used.insert(&ai.id().0);
                let same = from(base, "image").map(Node::id) == from(ai, "image").map(Node::id);
                if !same || size.dimension != params.dimension {
                    wrong.push(issue(GraphFault::Mismatch, ai.id()));
                }
                out.enhance = Some((ai.id(), *params));
            }
            (_, Some(other)) => wrong.push(issue(GraphFault::Order, other.id())),
            _ => {}
        }
        at = base;
    }
    if at.map(Node::id) != reference {
        wrong.push(issue(GraphFault::Reference, qc.id()));
    }
    if let Some(node @ Node::Resample { params, .. }) = at {
        used.insert(&node.id().0);
        out.resample = Some(*params);
        at = from(node, "image");
    }
    while let Some(node) = at {
        // Un graphe contrôlé n'a pas de cycle : cette marche finit toujours.
        used.insert(&node.id().0);
        match node.kind() {
            NodeKind::Decode | NodeKind::RawDevelop => break,
            NodeKind::Color | NodeKind::ClassicDenoise | NodeKind::MaskEdit | NodeKind::Remove => {
                out.steps.push(node);
            }
            _ => {
                wrong.push(issue(GraphFault::Order, node.id()));
                break;
            }
        }
        at = from(node, "image");
    }
    out.steps.reverse();
    for n in &w.nodes {
        match n {
            Node::Export { params, .. } if !profile(&params.profile) => {
                wrong.push(issue(GraphFault::Profile, n.id()));
            }
            Node::Export { params, .. } => out.exports.push(&params.profile),
            _ => {}
        }
        let works = port_of(n.kind()).is_some_and(|t| t == PortType::ImageArtifact);
        if works && !used.contains(n.id().0.as_str()) {
            wrong.push(issue(GraphFault::Unused, n.id()));
        }
    }
    if wrong.is_empty() {
        Ok(out)
    } else {
        Err(wrong)
    }
}

fn port_of(kind: NodeKind) -> Option<PortType> {
    kind.outputs().first().map(|p| p.1)
}

/// Profils d'export livrés : les mêmes que ceux de l'écran.
pub const PROFILES: [&str; 5] = [
    "web-jpeg",
    "print-tiff",
    "archive-png",
    "share-webp",
    "same-size-jpeg",
];

fn profile(id: &Slug) -> bool {
    PROFILES.contains(&id.0.as_str())
}

/// Contrôle complet : le graphe, puis ce que l'application sait en faire.
fn issues(w: &Workflow) -> (Vec<GraphIssue>, Vec<NodeId>) {
    match graph(w) {
        Err(found) => (found.into_iter().map(placed(w)).collect(), Vec::new()),
        Ok(order) => match chain(w) {
            Err(found) => (found, Vec::new()),
            Ok(_) => (Vec::new(), order.into_iter().cloned().collect()),
        },
    }
}

fn placed(w: &Workflow) -> impl Fn(GraphProblem) -> GraphIssue + '_ {
    |p| {
        let (node, edge) = match p.place {
            Place::Node(i) => (w.nodes.get(i).map(|n| n.id().clone()), None),
            Place::Edge(i) => (None, Some(i as u32)),
            Place::Graph => (None, None),
        };
        GraphIssue {
            fault: p.fault,
            node,
            edge,
            port: p.port.map(|p| Slug(p.to_owned())),
        }
    }
}

fn metric(m: MetricName, seen: Option<&Measured>, size: PixelSize) -> Option<f64> {
    let long = f64::from(size.width.max(size.height));
    match m {
        MetricName::LongEdgePx => Some(long),
        MetricName::NoiseLevel => seen?.noise,
        MetricName::Sharpness => seen?.sharpness,
        MetricName::ClippedHighlights => seen.map(|s| s.white),
        MetricName::ClippedShadows => seen.map(|s| s.black),
        MetricName::MeanLuma => seen.map(|s| s.brightness),
        // Le catalogue ne les garde pas : la condition prend sa branche « inconnu ».
        MetricName::CompressionLevel | MetricName::Iso => None,
    }
}

fn holds(op: CompareOp, a: f64, b: f64) -> bool {
    match op {
        CompareOp::Lt => a < b,
        CompareOp::Le => a <= b,
        CompareOp::Gt => a > b,
        CompareOp::Ge => a >= b,
    }
}

/// Port de sortie que chaque condition active, avec la valeur lue.
fn answers(
    w: &Workflow,
    read: impl Fn(MetricName) -> Option<f64>,
) -> BTreeMap<&str, (&'static str, MetricName, Option<f64>)> {
    let branches = w.nodes.iter().filter_map(|n| match n {
        Node::Branch { id, params } => {
            let value = read(params.metric);
            let port = match value {
                None => "unknown",
                Some(v) if holds(params.op, v, params.value) => "yes",
                Some(_) => "no",
            };
            Some((id.0.as_str(), (port, params.metric, value)))
        }
        _ => None,
    });
    branches.collect()
}

/// Une étape sans condition agit toujours.
fn active(
    w: &Workflow,
    node: &NodeId,
    answers: &BTreeMap<&str, (&'static str, MetricName, Option<f64>)>,
) -> bool {
    let gate = w.edges.iter().find(|e| end(&e.to) == (&node.0, "when"));
    gate.is_none_or(|e| {
        let (from, port) = end(&e.from);
        answers.get(from).is_some_and(|a| a.0 == port)
    })
}

fn node(id: &str, kind: &str, params: Value) -> Value {
    json!({"id": id, "type": kind, "params": params})
}

/// Enchaînement livré : corrections communes, corrections sous condition, taille, fichier.
struct Shipped {
    command: &'static str,
    preset: Option<&'static str>,
    /// Débruitage quand le bruit mesuré se voit.
    denoise: bool,
    long_edge: Option<u32>,
    enhance: bool,
    profiles: &'static [&'static str],
}

const SHIPPED: [Shipped; 11] = [
    grown("4k-upgrade", 3840),
    grown("8k-upgrade", 7680),
    grown("16k-upgrade", 15_360),
    look("identity-lock", None, &["web-jpeg"]),
    Shipped {
        long_edge: Some(3840),
        enhance: true,
        ..look("studio-quality", Some("studio-01"), &["web-jpeg"])
    },
    look("professional-portrait", Some("studio-01"), &["print-tiff"]),
    look(
        "institutional-photography",
        Some("institution-01"),
        &["web-jpeg", "print-tiff"],
    ),
    Shipped {
        long_edge: Some(3840),
        enhance: true,
        ..look("drone-enhance", Some("drone-01"), &["web-jpeg"])
    },
    look(
        "old-photo-restoration",
        Some("archive-01"),
        &["archive-png"],
    ),
    Shipped {
        denoise: true,
        ..look("low-light", Some("lowlight-01"), &["web-jpeg"])
    },
    look("print-ready", None, &["print-tiff"]),
];

const fn look(
    command: &'static str,
    preset: Option<&'static str>,
    profiles: &'static [&'static str],
) -> Shipped {
    Shipped {
        command,
        preset,
        denoise: false,
        long_edge: None,
        enhance: false,
        profiles,
    }
}

const fn grown(command: &'static str, edge: u32) -> Shipped {
    Shipped {
        long_edge: Some(edge),
        enhance: true,
        ..look(command, Some("natural-01"), &["web-jpeg"])
    }
}

impl Shipped {
    fn graph(&self) -> Value {
        let mut nodes = vec![
            node("photo", "INPUT", json!({})),
            node("open", "DECODE", json!({})),
            node("measure", "ANALYZE", json!({})),
            node("protect", "PROTECT", json!({"policy": "inherit"})),
        ];
        let mut edges = vec![
            ("photo.asset".to_owned(), "open.asset".to_owned()),
            ("open.image".into(), "measure.image".into()),
            ("open.image".into(), "protect.image".into()),
            ("measure.metrics".into(), "protect.metrics".into()),
        ];
        let mut link = |from: &str, to: &str| edges.push((from.to_owned(), to.to_owned()));
        let mut last = "open";
        if self.denoise {
            nodes.push(node(
                "noisy",
                "BRANCH",
                json!({"metric": "noise_level", "op": "ge", "value": 0.012}),
            ));
            nodes.push(node(
                "clean",
                "CLASSIC_DENOISE",
                json!({"luma": 0.3, "chroma": 0.5}),
            ));
            link("measure.metrics", "noisy.metrics");
            link("open.image", "clean.image");
            link("protect.context", "clean.context");
            link("noisy.yes", "clean.when");
            last = "clean";
        }
        if let Some(preset) = self.preset {
            nodes.push(node("look", "COLOR", json!({"preset": preset})));
            link(&format!("{last}.image"), "look.image");
            link("protect.context", "look.context");
            last = "look";
        }
        let mut reference = last;
        if let Some(edge) = self.long_edge {
            let size = json!({"mode": "long_edge", "pixels": edge});
            nodes.push(node(
                "size",
                "RESAMPLE",
                json!({"dimension": size, "mode": "fidelity", "upscaleOnly": true}),
            ));
            link(&format!("{last}.image"), "size.image");
            reference = "size";
            if self.enhance {
                nodes.push(node(
                    "detail",
                    "MODEL_ENHANCE",
                    json!({"dimension": size, "upscaleOnly": true,
                        "detailStrength": "policy_default", "ifUnavailable": "skip"}),
                ));
                nodes.push(node("blend", "COMPOSE", json!({})));
                link(&format!("{last}.image"), "detail.image");
                link("protect.context", "detail.context");
                link("size.image", "blend.reference");
                link("detail.image", "blend.candidate");
                link("protect.context", "blend.context");
                last = "blend";
            } else {
                last = "size";
            }
        }
        nodes.push(node("check", "QC", json!({})));
        nodes.push(node("ask", "REVIEW", json!({})));
        link(&format!("{last}.image"), "check.image");
        link(&format!("{reference}.image"), "check.reference");
        link("protect.context", "check.context");
        link("check.pending", "ask.pending");
        for (i, profile) in self.profiles.iter().enumerate() {
            let id = format!("file{}", i + 1);
            nodes.push(node(&id, "EXPORT", json!({"profile": profile})));
            link("check.approved", &format!("{id}.approved"));
            link("ask.approved", &format!("{id}.approved"));
        }
        let edges = edges
            .iter()
            .map(|(from, to)| json!({"from": from, "to": to}));
        json!({"schemaVersion": 1, "workflowId": self.command, "version": 1,
            "nodes": nodes, "edges": edges.collect::<Vec<_>>()})
    }
}

fn shipped() -> &'static [WorkflowEntry] {
    static READ: OnceLock<Vec<WorkflowEntry>> = OnceLock::new();
    READ.get_or_init(|| {
        let read = |s: &Shipped| {
            let id = Slug(s.command.to_owned());
            Some(WorkflowEntry {
                workflow: serde_json::from_value(s.graph()).ok()?,
                // L'écran traduit les noms livrés d'après leur identifiant.
                name: DisplayText(s.command.to_owned()),
                description: BlurbText(String::new()),
                shipped: true,
                command: Some(id),
            })
        };
        SHIPPED.iter().filter_map(read).collect()
    })
}

fn entry(name: String, description: String, graph: &str) -> Result<WorkflowEntry> {
    Ok(WorkflowEntry {
        workflow: serde_json::from_str(graph)?,
        name: DisplayText(name),
        description: BlurbText(description),
        shipped: false,
        command: None,
    })
}

/// Un enchaînement, dans une version précise ou dans la dernière.
pub fn stored(db: &Connection, id: &Slug, version: Option<u32>) -> Result<WorkflowEntry> {
    if let Some(e) = shipped().iter().find(|e| e.workflow.workflow_id == *id) {
        let same = version.is_none_or(|v| v == e.workflow.version);
        return if same { Ok(e.clone()) } else { Err(UNKNOWN) };
    }
    let sql = "SELECT w.name, w.description, v.graph_json FROM workflows w
               JOIN workflow_versions v ON v.workflow_id = w.id
               WHERE w.id = ?1 AND v.version = coalesce(?2, w.current_version)
                 AND (?2 IS NOT NULL OR w.removed_at IS NULL)";
    let row: Option<(String, String, String)> = db
        .query_row(sql, (&id.0, version), |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })
        .optional()?;
    let (name, description, graph) = row.ok_or(UNKNOWN)?;
    entry(name, description, &graph)
}

/// Écrit une version de plus. Une version écrite ne change jamais : un lot peut s'en servir.
fn store(db: &Connection, name: &str, description: &str, w: &Workflow) -> Result<(Slug, u32)> {
    let id = &w.workflow_id;
    let sql = "SELECT max(version) FROM workflow_versions WHERE workflow_id = ?1";
    let last: Option<u32> = db.query_row(sql, [&id.0], |r| r.get(0))?;
    if last.is_none() {
        let sql = "SELECT count(*) FROM workflows WHERE removed_at IS NULL";
        if db.query_row(sql, [], |r| r.get::<_, u32>(0))? >= MAX_PERSONAL {
            return Err(Fault::invalid("errors.too_many_workflows"));
        }
    }
    let version = last.map_or(1, |v| v.saturating_add(1));
    let mut kept = w.clone();
    kept.version = version;
    let graph = serde_json::to_string(&kept)?;
    db.execute(
        "INSERT INTO workflows(id, name, description, current_version) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(id) DO UPDATE SET name = ?2, description = ?3, current_version = ?4,
           removed_at = NULL",
        (&id.0, name, description, version),
    )?;
    db.execute(
        "INSERT INTO workflow_versions(workflow_id, version, graph_json, graph_hash, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        (&id.0, version, &graph, digest(&graph), now_ms()),
    )?;
    Ok((id.clone(), version))
}

/// Un enchaînement lu dans un fichier : toujours un nouveau, un fichier ne remplace pas le vôtre.
pub fn add_file(db: &Connection, data: &str) -> Result<Slug> {
    let file: WorkflowFile = decode(data).map_err(|_| NOT_ONE)?;
    if file.compatible_app_version > READS_UP_TO {
        return Err(Fault::invalid("files.preset_too_new"));
    }
    let mut w = file.workflow;
    w.workflow_id = own_id();
    runnable(&w)?;
    let name: String = file.name.0.chars().take(80).collect();
    Ok(save(db, name.trim(), &file.description.0, &w)?.0)
}

/// Le range si les styles qu'il cite existent.
fn save(db: &Connection, name: &str, description: &str, w: &Workflow) -> Result<(Slug, u32)> {
    for n in &w.nodes {
        if let Node::Color { params, .. } = n
            && let Some(preset) = &params.preset
        {
            find(db, preset)?;
        }
    }
    store(db, name, description, w)
}

fn own_id() -> Slug {
    let id = word(&JobId::random());
    Slug(format!("mine-{}", id.get(..13).unwrap_or(&id)))
}

/// Un graphe que l'application sait lancer, sinon le premier défaut trouvé.
pub fn runnable(w: &Workflow) -> Result<Chain<'_>> {
    chain(w).map_err(|_| Fault::invalid("errors.workflow_invalid"))
}

/// Ce que l'enchaînement fera à une photo.
pub struct Followed {
    pub recipe: Adjustments,
    pub photo: SimulatedPhoto,
    /// Pourquoi la photo est laissée de côté.
    pub refused: Option<&'static str>,
    /// Détail appris : fait ou non, et pourquoi non.
    pub enhance: Option<(StepState, Option<&'static str>)>,
}

impl Inner {
    pub fn list_workflows(&self) -> Result<WorkflowListResponse> {
        self.db(|db| {
            let sql = "SELECT w.name, w.description, v.graph_json FROM workflows w
                       JOIN workflow_versions v
                         ON v.workflow_id = w.id AND v.version = w.current_version
                       WHERE w.removed_at IS NULL ORDER BY w.name COLLATE NOCASE, w.id";
            let mut q = db.prepare_cached(sql)?;
            let rows = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            let mut items = shipped().to_vec();
            for row in rows {
                let (name, description, graph): (String, String, String) = row?;
                items.push(entry(name, description, &graph)?);
            }
            Ok(WorkflowListResponse { items })
        })
    }

    pub fn validate_workflow(
        &self,
        r: &WorkflowValidateRequest,
    ) -> Result<WorkflowValidateResponse> {
        let (mut issues, order) = issues(&r.workflow);
        issues.truncate(100);
        Ok(WorkflowValidateResponse { issues, order })
    }

    /// Retouche que l'enchaînement donne à une photo, et ce que fait chaque étape.
    pub fn follow(
        &self,
        db: &Connection,
        w: &Workflow,
        chain: &Chain<'_>,
        asset: AssetId,
    ) -> Result<Followed> {
        let seen = measured(db, asset)?;
        let (rules, mask) = self.known(db, asset, None)?;
        let before = recipe_of(db, asset, current_revision(db, asset)?)?;
        let answers = answers(w, |m| metric(m, seen.as_ref(), rules.size));
        let mut told: BTreeMap<&str, (StepState, Option<&'static str>)> = BTreeMap::new();
        let mut now = before.clone();
        let mut refused = None;
        for node in &chain.steps {
            let id = node.id();
            if !active(w, id, &answers) {
                told.insert(&id.0, (StepState::Skipped, Some("flow.not_needed")));
                continue;
            }
            match node {
                Node::Color { params, .. } => {
                    if let Some(preset) = &params.preset {
                        now = worn(&now, &find(db, preset)?)?;
                    }
                    if let Some(more) = &params.adjustments {
                        now = over(&now, more)?;
                    }
                }
                Node::ClassicDenoise { params, .. } => {
                    now.denoise_luma = Some(params.luma);
                    now.denoise_chroma = Some(params.chroma);
                }
                _ => {
                    told.insert(&id.0, (StepState::Unavailable, Some("flow.not_ready")));
                    // Un fichier sans l'étape demandée serait trompeur.
                    refused = Some("flow.step_missing");
                }
            }
        }
        let checked = rules.check(&now)?;
        if checked.decision.action == PolicyAction::Deny {
            refused = Some("flow.refused_by_mode");
        }
        let recipe = checked.adjustments.clone();
        let check = shown(checked, mask.as_ref());
        let size = match chain.resample {
            None => Ok(check.size),
            Some(p) => target(check.size, Some(p.dimension), p.upscale_only),
        };
        let size = match size {
            Ok(size) => Some(size),
            Err(e) if e.key.starts_with("plan.") => {
                refused = refused.or(Some(e.key));
                None
            }
            Err(e) => return Err(e),
        };
        let mut enhance = None;
        if let Some((id, p)) = chain.enhance {
            let state = if active(w, id, &answers) {
                (self.can_enhance(&rules, (check.size, size), p.detail_strength))
                    .map_or((StepState::Runs, None), |why| {
                        (StepState::Unavailable, Some(why))
                    })
            } else {
                (StepState::Skipped, Some("flow.not_needed"))
            };
            told.insert(&id.0, state);
            enhance = Some(state);
        }
        let steps = w.nodes.iter().map(|n| {
            let usual = match n {
                Node::Review { .. } => (StepState::MayWait, None),
                _ => (StepState::Runs, None),
            };
            let (state, reason) = told.get(n.id().0.as_str()).copied().unwrap_or(usual);
            let answer = answers.get(n.id().0.as_str());
            SimulatedStep {
                node: n.id().clone(),
                state,
                reason: reason.map(|r| MessageKey(r.into())),
                metric: answer.map(|a| a.1),
                value: answer.and_then(|a| a.2),
            }
        });
        let photo = SimulatedPhoto {
            asset_id: asset,
            steps: steps.collect(),
            check,
            size,
            refused: refused.map(|r| MessageKey(r.into())),
        };
        Ok(Followed {
            recipe,
            photo,
            refused,
            enhance,
        })
    }

    /// Pourquoi cette photo ne recevra pas de détail produit par IA. `None` : elle peut.
    fn can_enhance(
        &self,
        rules: &Rules,
        (from, to): (PixelSize, Option<PixelSize>),
        strength: DetailStrength,
    ) -> Option<&'static str> {
        if rules.mode == IdentityMode::Documentary {
            return Some(DOCUMENTARY.key);
        }
        self.unfit(rules, (from, to?), &detail(strength))
    }

    pub fn simulate_workflow(
        &self,
        r: &WorkflowSimulateRequest,
    ) -> Result<WorkflowSimulateResponse> {
        let chain = runnable(&r.workflow)?;
        let (mut photos, mut disk, mut total) = (Vec::new(), 0u64, 0u64);
        for asset in &r.asset_ids {
            let photo = self.db(|db| Ok(self.follow(db, &r.workflow, &chain, *asset)?.photo))?;
            if let Some(size) = photo.size {
                let (whole, channels) = self.asset_size(*asset)?;
                disk = disk.max(work_bytes(whole, channels) + work_bytes(size, channels));
                total += pixels(size);
            }
            photos.push(photo);
        }
        Ok(WorkflowSimulateResponse {
            photos,
            disk_bytes: disk,
            duration_ms: self.expected_duration(total, false)?,
        })
    }

    pub fn save_workflow(&self, r: &WorkflowSaveRequest) -> Result<WorkflowSaveResponse> {
        runnable(&r.workflow)?;
        self.transaction(|db| {
            let mut w = r.workflow.clone();
            let sql = "SELECT 1 FROM workflows WHERE id = ?1 AND removed_at IS NULL";
            if !db.prepare(sql)?.exists([&w.workflow_id.0])? {
                w.workflow_id = own_id();
            }
            let (workflow_id, version) = save(db, r.name.0.trim(), &r.description.0, &w)?;
            Ok(WorkflowSaveResponse {
                workflow_id,
                version,
            })
        })
    }

    /// Le retire de la galerie. Ses versions restent : l'historique d'un lot les cite.
    pub fn delete_workflow(&self, r: &WorkflowDeleteRequest) -> Result<Empty> {
        self.db(|db| {
            let sql = "UPDATE workflows SET removed_at = ?2 WHERE id = ?1 AND removed_at IS NULL";
            match db.execute(sql, (&r.workflow_id.0, now_ms()))? {
                0 => Err(UNKNOWN),
                _ => Ok(Empty {}),
            }
        })
    }

    pub fn import_workflows(&self, r: &WorkflowImportRequest) -> Result<WorkflowImportResponse> {
        let (mut added, mut refused) = (Vec::new(), empty_report());
        for grant in &r.grant_ids {
            let path = self.granted(*grant, None)?;
            match self.import_workflow(&path) {
                Ok(id) => added.push(id),
                Err(e) => {
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    let key = match e.key {
                        k if k.starts_with("files.") => k,
                        "errors.preset_unknown" => "files.workflow_preset",
                        "errors.workflow_invalid" => "files.not_a_workflow",
                        "errors.too_many_workflows" => "files.too_many",
                        _ => "files.unreadable",
                    };
                    reject(&mut refused, &name, key);
                }
            }
        }
        Ok(WorkflowImportResponse {
            added,
            refused: refused.items,
        })
    }

    fn import_workflow(&self, path: &Path) -> Result<Slug> {
        let mut data = String::new();
        let read = File::open(path)?
            .take(MAX_FILE as u64 + 1)
            .read_to_string(&mut data);
        match read {
            Err(e) if e.kind() == ErrorKind::InvalidData => return Err(NOT_ONE),
            other => other?,
        };
        if data.len() > MAX_FILE {
            return Err(Fault::invalid("files.too_large"));
        }
        self.transaction(|db| add_file(db, &data))
    }

    pub fn export_workflow(&self, r: &WorkflowExportRequest) -> Result<WorkflowExportResponse> {
        let folder = self.granted(r.folder_grant_id, Some(GrantKind::Folder))?;
        let kept = self.db(|db| stored(db, &r.workflow_id, None))?;
        let stem = names::clean(&kept.name.0);
        let file = WorkflowFile {
            schema_version: SchemaV1,
            name: kept.name,
            description: kept.description,
            compatible_app_version: READS_UP_TO,
            workflow: kept.workflow,
        };
        let draft = folder.join(format!(".{}.partial", word(&JobId::random())));
        let mut out = File::create_new(&draft)?;
        let written = out
            .write_all(serde_json::to_string_pretty(&file)?.as_bytes())
            .and_then(|()| out.sync_all());
        drop(out);
        let named = written.and_then(|()| names::publish_free(&draft, &folder, &stem, EXTENSION));
        if named.is_err() {
            let _ = fs::remove_file(&draft);
        }
        Ok(WorkflowExportResponse {
            file_name: names::display(&named?),
        })
    }
}

/// Réglages posés par-dessus d'autres, un par un.
fn over(base: &Adjustments, more: &Adjustments) -> Result<Adjustments> {
    let (mut all, more) = (serde_json::to_value(base)?, serde_json::to_value(more)?);
    if let (Some(all), Value::Object(more)) = (all.as_object_mut(), more) {
        all.extend(more);
    }
    Ok(serde_json::from_value(all)?)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn every_shipped_one_can_run() {
        assert_eq!(shipped().len(), SHIPPED.len());
        for (e, s) in shipped().iter().zip(&SHIPPED) {
            let (found, order) = issues(&e.workflow);
            assert!(found.is_empty(), "{} : {found:?}", s.command);
            assert_eq!(order.len(), e.workflow.nodes.len());
            let read = chain(&e.workflow).unwrap();
            assert_eq!(read.exports.len(), s.profiles.len());
            let asks = |n: &&Node| n.kind() == NodeKind::Review;
            assert_eq!(e.workflow.nodes.iter().filter(asks).count(), 1);
            assert_eq!(read.enhance.is_some(), s.enhance);
        }
    }

    #[test]
    fn a_correction_after_the_size_is_refused() {
        let mut graph = grown("x", 3840).graph();
        let text = graph.to_string();
        // `look` après `size` : l'application ne sait pas corriger une image déjà agrandie.
        let swapped = text
            .replace(
                r#"{"from":"open.image","to":"look.image"}"#,
                r#"{"from":"size.image","to":"look.image"}"#,
            )
            .replace(
                r#"{"from":"look.image","to":"size.image"}"#,
                r#"{"from":"open.image","to":"size.image"}"#,
            );
        graph = serde_json::from_str(&swapped).unwrap();
        let w: Workflow = serde_json::from_value(graph).unwrap();
        assert!(chain(&w).is_err());
    }

    #[test]
    fn a_condition_reads_the_measure() {
        let entry = shipped()
            .iter()
            .find(|e| e.workflow.workflow_id.0 == "low-light");
        let w = &entry.unwrap().workflow;
        let clean = NodeId("clean".into());
        let on = |v| active(w, &clean, &answers(w, |_| v));
        assert_eq!(
            (on(Some(0.03)), on(Some(0.001)), on(None)),
            (true, false, false)
        );
    }
}
