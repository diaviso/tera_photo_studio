//! Workflows (doc 09) : un graphe sans cycle, dont chaque sortie est contrôlée.
//!
//! Le schéma vérifie la forme ; [`check_graph`] vérifie les branchements. La
//! politique IdentityLock s'applique en plus, au moment du plan.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::adjustments::Adjustments;
use crate::common::{DimensionSpec, Empty, Inherit, SchemaV1, Slug, Unit};
use crate::decode::{Contract, Problem};

pub const MAX_NODES: usize = 100;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkflowRef {
    pub workflow_id: Slug,
    #[schemars(range(min = 1))]
    pub version: u32,
}

#[derive(
    Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(transparent)]
pub struct NodeId(#[schemars(regex(pattern = "^[a-z][a-z0-9_]{0,31}$"))] pub String);

/// Extrémité d'un lien : `noeud.port`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct PortRef(#[schemars(regex(pattern = r"^[a-z][a-z0-9_]{0,31}\.[a-z]{1,16}$"))] pub String);

impl PortRef {
    fn split(&self) -> (&str, &str) {
        self.0.split_once('.').unwrap_or((&self.0, ""))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Edge {
    pub from: PortRef,
    pub to: PortRef,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProtectParams {
    pub policy: Inherit,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ColorParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<Slug>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub adjustments: Option<Adjustments>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DenoiseParams {
    pub luma: Unit,
    pub chroma: Unit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ResampleMode {
    Fidelity,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ResampleNodeParams {
    pub dimension: DimensionSpec,
    pub mode: ResampleMode,
    pub upscale_only: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PolicyDefault {
    PolicyDefault,
}

/// Dosage du détail IA : celui de la politique, ou une valeur qu'elle plafonne.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum DetailStrength {
    Named(PolicyDefault),
    Value(Unit),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum IfUnavailable {
    /// L'étape est sautée et le rapport le dit.
    Skip,
    Fail,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EnhanceParams {
    pub dimension: DimensionSpec,
    pub upscale_only: bool,
    pub detail_strength: DetailStrength,
    pub if_unavailable: IfUnavailable,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RestoreParams {
    pub strength: Unit,
    pub if_unavailable: IfUnavailable,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MaskEditParams {
    pub adjustments: Adjustments,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RemoveParams {
    pub if_unavailable: IfUnavailable,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExportParams {
    pub profile: Slug,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MetricName {
    LongEdgePx,
    NoiseLevel,
    Sharpness,
    CompressionLevel,
    ClippedHighlights,
    ClippedShadows,
    MeanLuma,
    Iso,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CompareOp {
    Lt,
    Le,
    Gt,
    Ge,
}

/// Comparaison d'une mesure à un nombre. Une mesure inconnue active `unknown`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BranchParams {
    pub metric: MetricName,
    pub op: CompareOp,
    #[schemars(range(min = -1_000_000.0, max = 1_000_000.0))]
    pub value: f64,
}

macro_rules! nodes {
    ($($variant:ident = $name:literal ($params:ty)),* $(,)?) => {
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
        #[serde(tag = "type", deny_unknown_fields)]
        pub enum Node {$(
            #[serde(rename = $name)]
            $variant { id: NodeId, params: $params },
        )*}

        impl Node {
            pub fn id(&self) -> &NodeId {
                match self { $(Self::$variant { id, .. } => id),* }
            }
            pub fn kind(&self) -> NodeKind {
                match self { $(Self::$variant { .. } => NodeKind::$variant),* }
            }
        }

        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum NodeKind { $($variant),* }

        impl NodeKind {
            pub const ALL: &[(&str, Self)] = &[$(($name, Self::$variant)),*];
        }
    };
}

nodes! {
    Input = "INPUT"(Empty),
    Probe = "PROBE"(Empty),
    Decode = "DECODE"(Empty),
    RawDevelop = "RAW_DEVELOP"(Empty),
    Analyze = "ANALYZE"(Empty),
    Protect = "PROTECT"(ProtectParams),
    Color = "COLOR"(ColorParams),
    ClassicDenoise = "CLASSIC_DENOISE"(DenoiseParams),
    MaskEdit = "MASK_EDIT"(MaskEditParams),
    Remove = "REMOVE"(RemoveParams),
    Resample = "RESAMPLE"(ResampleNodeParams),
    ModelEnhance = "MODEL_ENHANCE"(EnhanceParams),
    Restore = "RESTORE"(RestoreParams),
    Compose = "COMPOSE"(Empty),
    Qc = "QC"(Empty),
    Review = "REVIEW"(Empty),
    Export = "EXPORT"(ExportParams),
    Branch = "BRANCH"(BranchParams),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PortType {
    AssetRef,
    ImageArtifact,
    MaskRef,
    Metrics,
    ProtectionContext,
    ReviewToken,
    ApprovedArtifact,
    ExportReceipt,
    /// Activation d'un nœud facultatif par `BRANCH`.
    Flow,
}

pub type Ports = &'static [(&'static str, PortType)];

impl NodeKind {
    /// Entrées obligatoires.
    pub fn inputs(self) -> Ports {
        use PortType::*;
        match self {
            Self::Input => &[],
            Self::Probe | Self::Decode | Self::RawDevelop => &[("asset", AssetRef)],
            Self::Analyze | Self::Resample => &[("image", ImageArtifact)],
            Self::Protect => &[("image", ImageArtifact), ("metrics", Metrics)],
            Self::Color | Self::ClassicDenoise | Self::ModelEnhance | Self::Restore => {
                &[("image", ImageArtifact), ("context", ProtectionContext)]
            }
            Self::MaskEdit | Self::Remove => &[
                ("image", ImageArtifact),
                ("mask", MaskRef),
                ("context", ProtectionContext),
            ],
            Self::Compose => &[
                ("reference", ImageArtifact),
                ("candidate", ImageArtifact),
                ("context", ProtectionContext),
            ],
            Self::Qc => &[
                ("image", ImageArtifact),
                ("reference", ImageArtifact),
                ("context", ProtectionContext),
            ],
            Self::Review => &[("pending", ReviewToken)],
            Self::Export => &[("approved", ApprovedArtifact)],
            Self::Branch => &[("metrics", Metrics)],
        }
    }

    pub fn outputs(self) -> Ports {
        use PortType::*;
        match self {
            // `mask` : masque dessiné à la main sur cette photo, s'il existe.
            Self::Input => &[("asset", AssetRef), ("mask", MaskRef)],
            Self::Probe | Self::Analyze => &[("metrics", Metrics)],
            Self::Decode
            | Self::RawDevelop
            | Self::Color
            | Self::ClassicDenoise
            | Self::MaskEdit
            | Self::Remove
            | Self::Resample
            | Self::ModelEnhance
            | Self::Restore
            | Self::Compose => &[("image", ImageArtifact)],
            Self::Protect => &[("context", ProtectionContext)],
            Self::Qc => &[("approved", ApprovedArtifact), ("pending", ReviewToken)],
            Self::Review => &[("approved", ApprovedArtifact)],
            Self::Export => &[("receipt", ExportReceipt)],
            Self::Branch => &[("yes", Flow), ("no", Flow), ("unknown", Flow)],
        }
    }

    /// Nœuds qu'un `BRANCH` peut désactiver par le port facultatif `when` : ils
    /// rendent alors leur image d'entrée inchangée.
    pub fn accepts_when(self) -> bool {
        matches!(
            self,
            Self::Color | Self::ClassicDenoise | Self::ModelEnhance | Self::Restore
        )
    }

    /// Ces nœuds produisent un candidat : leur image ne peut jamais servir de
    /// référence de protection, même indirectement.
    pub fn taints_reference(self) -> bool {
        matches!(
            self,
            Self::MaskEdit | Self::Remove | Self::ModelEnhance | Self::Restore | Self::Compose
        )
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Workflow {
    pub schema_version: SchemaV1,
    pub workflow_id: Slug,
    #[schemars(range(min = 1))]
    pub version: u32,
    #[schemars(length(min = 1, max = MAX_NODES))]
    pub nodes: Vec<Node>,
    #[schemars(length(max = 400))]
    pub edges: Vec<Edge>,
}

impl Contract for Workflow {
    fn problems(&self) -> Vec<Problem> {
        check_graph(self).err().unwrap_or_default()
    }
}

fn port(ports: Ports, name: &str) -> Option<PortType> {
    ports.iter().find(|(n, _)| *n == name).map(|(_, t)| *t)
}

/// Défaut d'un graphe. Les six derniers viennent de ce que l'application sait calculer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GraphFault {
    Repeated,
    OneInput,
    NoExport,
    UnknownOutput,
    UnknownInput,
    RepeatedLink,
    Types,
    Taken,
    Missing,
    Tainted,
    Cycle,
    NoControl,
    /// Un seul contrôle par enchaînement : tous les fichiers viennent du même maître.
    Several,
    Order,
    Mismatch,
    Reference,
    Profile,
    Unused,
}

impl GraphFault {
    fn text(self) -> &'static str {
        match self {
            Self::Repeated => "identifiant répété",
            Self::OneInput => "il faut exactement un nœud INPUT",
            Self::NoExport => "il faut au moins un nœud EXPORT",
            Self::UnknownOutput => "sortie inconnue",
            Self::UnknownInput => "entrée inconnue",
            Self::RepeatedLink => "lien répété",
            Self::Types => "les deux ports n'ont pas le même type",
            Self::Taken => "cette entrée est déjà reliée",
            Self::Missing => "entrée non reliée",
            Self::Tainted => {
                "la référence de protection vient d'une image retouchée ou produite par IA"
            }
            Self::Cycle => "le graphe contient un cycle",
            Self::NoControl => "il faut un nœud QC",
            Self::Several => "un seul nœud QC par enchaînement",
            Self::Order => "cette étape n'est pas à sa place",
            Self::Mismatch => "les deux tailles comparées ne sont pas les mêmes",
            Self::Reference => "le contrôle se compare à une autre image",
            Self::Profile => "profil d'export inconnu",
            Self::Unused => "cette étape ne mène nulle part",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Node(usize),
    Edge(usize),
    Graph,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GraphProblem {
    pub fault: GraphFault,
    pub place: Place,
    /// Entrée en cause, ou bout du lien.
    pub port: Option<&'static str>,
}

/// Même contrôle, réglages compris, dit comme un problème de contrat.
pub fn check_graph(w: &Workflow) -> Result<Vec<&NodeId>, Vec<Problem>> {
    let params = w.nodes.iter().enumerate();
    let mut out: Vec<Problem> = params.flat_map(|(i, n)| param_problems(n, i)).collect();
    let order = graph(w).map_err(|found| {
        out.extend(found.iter().map(|p| {
            let at = match (p.place, p.fault) {
                (Place::Node(i), GraphFault::Repeated) => format!("/nodes/{i}/id"),
                (Place::Node(i), _) => format!("/nodes/{i}"),
                (Place::Edge(i), _) => match p.port {
                    Some(end) => format!("/edges/{i}/{end}"),
                    None => format!("/edges/{i}"),
                },
                (Place::Graph, GraphFault::Cycle) => "/edges".to_owned(),
                (Place::Graph, _) => "/nodes".to_owned(),
            };
            Problem::new(at, p.fault.text())
        }));
    });
    match order {
        Ok(order) if out.is_empty() => Ok(order),
        _ => Err(out),
    }
}

/// Vérifie les branchements et rend un ordre d'exécution stable.
pub fn graph(w: &Workflow) -> Result<Vec<&NodeId>, Vec<GraphProblem>> {
    let mut out = Vec::new();
    let node = |i, fault, port| GraphProblem {
        fault,
        place: Place::Node(i),
        port,
    };
    let edge = |i, fault, port| GraphProblem {
        fault,
        place: Place::Edge(i),
        port,
    };
    let whole = |fault| GraphProblem {
        fault,
        place: Place::Graph,
        port: None,
    };
    let mut nodes: HashMap<&str, &Node> = HashMap::new();
    for (i, n) in w.nodes.iter().enumerate() {
        if nodes.insert(&n.id().0, n).is_some() {
            out.push(node(i, GraphFault::Repeated, None));
        }
    }
    let count = |k| w.nodes.iter().filter(|n| n.kind() == k).count();
    if count(NodeKind::Input) != 1 {
        out.push(whole(GraphFault::OneInput));
    }
    if count(NodeKind::Export) == 0 {
        out.push(whole(GraphFault::NoExport));
    }

    let mut fed: HashMap<(&str, &str), usize> = HashMap::new();
    let mut next: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    let mut before: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut references = Vec::new();
    let mut seen = HashSet::new();
    for (i, e) in w.edges.iter().enumerate() {
        let ((from, from_port), (to, to_port)) = (e.from.split(), e.to.split());
        let source = nodes.get(from).map(|n| n.kind());
        let target = nodes.get(to).map(|n| n.kind());
        let given = source.and_then(|k| port(k.outputs(), from_port));
        let wanted = target.and_then(|k| match to_port {
            "when" if k.accepts_when() => Some(PortType::Flow),
            _ => port(k.inputs(), to_port),
        });
        if given.is_none() {
            out.push(edge(i, GraphFault::UnknownOutput, Some("from")));
        }
        if wanted.is_none() {
            out.push(edge(i, GraphFault::UnknownInput, Some("to")));
        }
        if !seen.insert((&e.from.0, &e.to.0)) {
            out.push(edge(i, GraphFault::RepeatedLink, None));
        }
        let (Some(given), Some(wanted)) = (given, wanted) else {
            continue;
        };
        if given != wanted {
            out.push(edge(i, GraphFault::Types, None));
        }
        let feeds = fed.entry((to, to_port)).or_default();
        *feeds += 1;
        // `approved` peut venir de QC ou de REVIEW : un seul des deux se produit.
        if *feeds > 1 && wanted != PortType::ApprovedArtifact {
            out.push(edge(i, GraphFault::Taken, Some("to")));
        }
        if to_port == "reference" {
            references.push((i, from));
        }
        next.entry(from).or_default().insert(to);
        before.entry(to).or_default().push(from);
    }
    for (i, n) in w.nodes.iter().enumerate() {
        for (name, _) in n.kind().inputs() {
            if !fed.contains_key(&(n.id().0.as_str(), *name)) {
                out.push(node(i, GraphFault::Missing, Some(*name)));
            }
        }
    }

    // Une référence doit descendre uniquement de traitements classiques.
    for (i, start) in references {
        let mut todo = vec![start];
        let mut visited = HashSet::new();
        while let Some(id) = todo.pop() {
            if !visited.insert(id) {
                continue;
            }
            if nodes.get(id).is_some_and(|n| n.kind().taints_reference()) {
                out.push(edge(i, GraphFault::Tainted, None));
                break;
            }
            todo.extend(before.get(id).into_iter().flatten());
        }
    }

    // Tri topologique, à égalité dans l'ordre du fichier.
    let mut waiting: HashMap<&str, usize> = HashMap::new();
    for targets in next.values() {
        for t in targets {
            *waiting.entry(t).or_default() += 1;
        }
    }
    let mut order = Vec::new();
    let mut done = HashSet::new();
    while let Some(n) = w.nodes.iter().find(|n| {
        let id = n.id().0.as_str();
        !done.contains(id) && waiting.get(id).copied().unwrap_or(0) == 0
    }) {
        let id = n.id().0.as_str();
        done.insert(id);
        order.push(n.id());
        for t in next.get(id).into_iter().flatten() {
            if let Some(c) = waiting.get_mut(t) {
                *c -= 1;
            }
        }
    }
    if done.len() != nodes.len() {
        out.push(whole(GraphFault::Cycle));
    }
    if out.is_empty() { Ok(order) } else { Err(out) }
}

fn param_problems(node: &Node, i: usize) -> Vec<Problem> {
    let at = format!("/nodes/{i}/params");
    match node {
        Node::Color { params, .. } => {
            let mut out = Vec::new();
            if params.preset.is_none() && params.adjustments.is_none() {
                out.push(Problem::new(&at, "un preset ou des réglages sont attendus"));
            }
            if let Some(a) = &params.adjustments {
                out.extend(a.problems(&format!("{at}/adjustments")));
            }
            out
        }
        Node::MaskEdit { params, .. } => params.adjustments.problems(&format!("{at}/adjustments")),
        _ => Vec::new(),
    }
}
