// Fichier généré par contracts/generate.mjs. Ne pas modifier à la main.

/**
 * Plafond de l'exposition automatique, en EV.
 */
export type AutoExposureEv = number
/**
 * Réglage de -100 à 100, neutre à 0.
 */
export type Percent = number
/**
 * Fraction entre 0 et 1.
 */
export type Unit = number
/**
 * Point d'une courbe : `[x, y]`, entre 0 et 1.
 * 
 * @minItems 2
 * @maxItems 2
 */
export type CurvePoint = number[]
/**
 * Courbe : de 2 à 32 points, x strictement croissants.
 * 
 * @minItems 2
 * @maxItems 32
 */
export type Curve = CurvePoint[]
/**
 * Exposition en EV.
 */
export type ExposureEv = number
/**
 * Angle en degrés.
 */
export type Degrees = number
/**
 * Profil ICC ou LUT importé.
 */
export type ColorProfileId = string
/**
 * Ce qui remplace une zone. La photo d'origine n'est jamais touchée (doc 19, classe E).
 */
export type Fill = ({
kind: "transparent"
} | {
blue: Unit
green: Unit
kind: "color"
red: Unit
})
export type MaskShape = ({
kind: "brush"
/**
 * @minItems 1
 * @maxItems 200
 */
strokes: Stroke[]
} | {
from: Position
kind: "linear"
to: Position
} | {
angle: Degrees
center: Position
feather: Unit
kind: "radial"
radius_x: number
radius_y: number
} | {
at: Position
kind: "similar"
tolerance: Unit
/**
 * Seulement ce qui rejoint ce point sans interruption.
 */
touching: boolean
} | {
kind: "sky"
})
/**
 * Position dans l'image redressée, de 0 à 1 sur chaque côté.
 * 
 * @minItems 2
 * @maxItems 2
 */
export type Position = number[]
/**
 * @minItems 1
 * @maxItems 16
 */
export type Masks = Mask[]
/**
 * Poids d'un canal en noir et blanc.
 */
export type ChannelWeight = number
/**
 * Comment une réparation prend sa matière.
 */
export type RepairKind = ("heal" | "clone")
/**
 * Écart entre deux endroits de la photo, en fractions de chaque côté.
 * 
 * @minItems 2
 * @maxItems 2
 */
export type Offset = number[]
/**
 * @minItems 1
 * @maxItems 300
 */
export type Repairs = Repair[]
/**
 * Rayon de netteté en pixels.
 */
export type RadiusPx = number
/**
 * Teinte sur le cercle, en degrés.
 */
export type HueDegrees = number
/**
 * Saturation d'un virage partiel.
 */
export type ToneSaturation = number
/**
 * Température en kelvins, RAW seulement.
 */
export type Kelvin = number
/**
 * Où le modèle peut agir.
 */
export type AllowedZone = ("analysis_only" | "outside_protected_only" | "restoration_with_consent")
export type ErrorCode = ("INVALID_INPUT" | "NOT_FOUND" | "PERMISSION_DENIED" | "SOURCE_CHANGED" | "FORMAT_UNSUPPORTED" | "MODEL_UNAVAILABLE" | "ENGINE_UNAVAILABLE" | "LICENSE_BLOCKED" | "GPU_OOM" | "OUT_OF_SPACE" | "GUARD_REJECTED" | "REVIEW_REQUIRED" | "CONSENT_REQUIRED" | "BUDGET_EXCEEDED" | "NETWORK" | "RATE_LIMIT" | "REMOTE_UNKNOWN" | "CANCELLED" | "TIMEOUT" | "PROTOCOL_MISMATCH" | "INTERNAL")
/**
 * Clé d'un texte traduit par l'interface.
 */
export type MessageKey = string
/**
 * Valeur simple, sans chemin ni donnée personnelle.
 */
export type SafeValue = (boolean | number | string)
/**
 * Suit une action de bout en bout.
 */
export type CorrelationId = string
/**
 * Version de l'application : trois nombres.
 */
export type AppVersion = string
/**
 * Image produite : référence, candidat, maître ou rendu.
 */
export type ArtifactId = string
/**
 * Version immuable d'une recette.
 */
export type RevisionId = string
/**
 * Empreinte SHA-256, en hexadécimal minuscule.
 */
export type Sha256Hex = string
/**
 * Photo du catalogue.
 */
export type AssetId = string
/**
 * Choix de l'utilisateur pendant le tri.
 */
export type AssetFlag = ("unmarked" | "picked" | "rejected")
/**
 * Texte libre, sur plusieurs lignes. Peut être vide.
 */
export type NoteText = string
/**
 * Album.
 */
export type CollectionId = string
/**
 * Bits par canal.
 */
export type BitDepth = (8 | 16)
/**
 * Texte affiché, sans caractère de contrôle.
 */
export type DisplayText = string
/**
 * Mode de protection (doc 05). Jamais fourni par un preset ou un workflow.
 */
export type IdentityMode = ("STRICT" | "PRO" | "RESTORATION" | "DOCUMENTARY")
/**
 * État de couverture des personnes (ADR-12).
 */
export type CoverageState = ("CONFIRMED" | "RELIABLE" | "NONE_FOUND" | "UNCERTAIN")
/**
 * Date et heure UTC.
 */
export type Timestamp = string
/**
 * Type de média.
 */
export type MediaType = string
/**
 * Remarque de l'analyse : une suggestion, jamais une décision.
 */
export type PhotoSignal = ("blurry" | "dark" | "bright")
export type AssetStatus = ("available" | "missing" | "changed")
/**
 * Date de prise de vue, à l'heure de l'appareil.
 */
export type PhotoDate = string
/**
 * Accès accordé par une boîte de choix de Windows.
 */
export type GrantId = string
/**
 * Projet.
 */
export type ProjectId = string
/**
 * Dossier contenant des originaux.
 */
export type FolderId = string
/**
 * Étiquette.
 */
export type TagId = string
export type LibraryView = (("all" | "last_import" | "picked" | "rejected" | "enlarged") | "to_check" | "nobody_seen" | "missing" | "removed")
export type AssetSort = ("imported" | "taken" | "name" | "rating" | "sharpness" | "format" | "camera" | "pixels")
/**
 * Nom donné par l'utilisateur : ni vide, ni bordé d'espaces.
 */
export type ShortName = string
/**
 * Fond derrière la photo : toujours neutre, pour ne pas fausser les couleurs.
 */
export type Backdrop = ("black" | "grey" | "white")
/**
 * Copie de sûreté du catalogue.
 */
export type BackupId = string
/**
 * Pourquoi la copie a été faite. `before_restore` : le catalogue qu'une sauvegarde a remplacé.
 */
export type BackupKind = ("daily" | "migration" | "manual" | "before_restore")
/**
 * Lot.
 */
export type BatchId = string
/**
 * Taille demandée.
 */
export type DimensionSpec = ({
factor: ScaleFactor
mode: "scale"
} | {
mode: "long_edge"
pixels: number
} | {
fit: Fit
height: number
mode: "box"
/**
 * Couleur des bandes, avec `pad`. Absente : blanc.
 */
paper?: (Paper | null)
width: number
})
/**
 * Facteur d'agrandissement proposé.
 */
export type ScaleFactor = (2 | 3 | 4 | 8)
export type Fit = ("contain" | "cover" | "pad")
export type Paper = ("white" | "black")
/**
 * Nom technique court : preset, workflow, profil, politique.
 */
export type Slug = string
/**
 * Plan figé, de lot ou d'export.
 */
export type PlanId = string
export type ReportFormat = ("csv" | "json")
/**
 * `auto` : la langue de Windows.
 */
export type Language = ("auto" | "fr" | "en")
/**
 * Consentement accordé.
 */
export type ConsentId = string
/**
 * Rangement que l'on peut annuler.
 */
export type ChangeId = string
/**
 * Travail de la file.
 */
export type JobId = string
export type BenchmarkTask = ("develop" | "enlarge" | "learnt_processor" | "learnt_graphics")
/**
 * Description facultative, sur une ligne. Peut être vide.
 */
export type BlurbText = string
export type MetricName = ("long_edge_px" | "noise_level" | "sharpness" | "compression_level" | "clipped_highlights" | "clipped_shadows" | "mean_luma" | "iso")
export type CompareOp = ("lt" | "le" | "gt" | "ge")
/**
 * Mois du calendrier, en temps universel.
 */
export type CalendarMonth = string
/**
 * Requête envoyée à un worker.
 */
export type RequestId = string
export type GpuVendor = ("nvidia" | "intel" | "amd" | "other")
export type CatalogScope = ("assets" | "projects")
/**
 * Seul format accepté : aucun fichier capable d'exécuter du code.
 */
export type ModelFormat = "onnx"
/**
 * Adresse HTTPS.
 */
export type HttpsUrl = string
export type InputColor = ("srgb" | "linear-srgb")
export type InputRange = ("0..1" | "0..255")
/**
 * Classe d'une opération (doc 19).
 */
export type OperationClass = ("A" | "B" | "C" | "D" | "E")
export type TargetOs = "windows-x64"
/**
 * Moteur de calcul (ADR-05).
 */
export type Provider2 = ("cpu" | "directml" | "openvino" | "tensorrt_rtx")
export type ModelKind = ("super_resolution" | "denoise" | "restoration" | "inpainting" | "face_detection" | "person_detection" | "segmentation")
/**
 * Droit établi par une preuve, ou inconnu.
 */
export type Right = ("yes" | "no" | "unknown")
/**
 * Version d'un modèle : aussi un nom de dossier.
 */
export type ModelRelease = string
/**
 * `measured` : compté dans l'image. `estimated` : déduit, à vérifier de ses yeux.
 */
export type Certainty = ("measured" | "estimated")
export type ChipKind = ("graphics" | "processor")
export type CohortId = string
export type CollectionKind = ("manual" | "smart")
/**
 * Fichier déjà présent à destination. Un original n'est jamais remplacé.
 */
export type CollisionPolicy = ("rename" | "skip" | "replace")
/**
 * `reserved` : envoi en cours. `estimate` : fini, au prix annoncé. `actual` : montant donné
 * par le service. `unknown` : personne ne sait encore ; compté au maximum.
 */
export type CostState = ("reserved" | "estimate" | "actual" | "unknown" | "released")
/**
 * Envoi d'une image à un service externe.
 */
export type RemoteTaskId = string
/**
 * Position de lecture d'une liste, opaque pour l'interface.
 */
export type Cursor = string
/**
 * Ce que l'utilisateur dit d'une photo : personne n'y est, les zones montrées couvrent
 * tout le monde, ou rien, et l'avis de l'application revient.
 */
export type CoverageAnswer = ("nobody" | "zones" | "forget")
/**
 * `expert` montre les mesures, empreintes et options avancées.
 */
export type DetailLevel = ("simple" | "expert")
/**
 * Dosage du détail IA : celui de la politique, ou une valeur qu'elle plafonne.
 */
export type DetailStrength = (PolicyDefault | Unit)
export type PolicyDefault = "policy_default"
export type DeviceInks = ("rgb" | "cmyk")
export type DeviceKind = ("screen" | "printer")
export type Motion = ("full" | "less")
export type Theme = ("auto" | "dark" | "light")
export type DuplicateKind = ("copies" | "similar" | "series")
/**
 * Extrémité d'un lien : `noeud.port`.
 */
export type PortRef = string
/**
 * Espace couleur du fichier exporté.
 */
export type OutputColor = ({
kind: "srgb"
} | {
kind: "display_p3"
} | {
kind: "adobe_rgb"
} | {
kind: "prophoto"
} | {
kind: "custom"
profileId: ColorProfileId
})
export type OutputFormat = ("jpeg" | "png" | "tiff" | "webp")
/**
 * Informations de prise de vue conservées dans le fichier exporté.
 */
export type MetadataPolicy = (("all" | "none") | "without_gps")
/**
 * Filigrane enregistré.
 */
export type WatermarkId = string
export type IfUnavailable = ("fail" | "skip")
export type EventBody = ({
event: "job.progress"
payload: JobProgress
} | {
event: "job.state"
payload: JobStateChanged
} | {
event: "batch.state"
payload: BatchStateChanged
} | {
event: "preview.ready"
payload: PreviewReady
} | {
event: "preview.error"
payload: PreviewFailed
} | {
event: "catalog.changed"
payload: CatalogChanged
} | {
event: "guard.reviewRequired"
payload: ReviewRequired
} | {
event: "export.state"
payload: ExportStateChanged
} | {
event: "model.state"
payload: ModelStateChanged
} | {
event: "storage.warning"
payload: StorageWarning
})
export type JobPhase = (("prepare" | "wait" | "receive" | "decode" | "process" | "compose" | "check" | "encode" | "publish") | "send")
/**
 * État d'un travail (doc 09).
 */
export type JobState = ("queued" | "planning" | "running" | "qc" | "needs_review" | "ready_export" | "exporting" | "completed" | "pause_requested" | "paused" | "cancel_requested" | "cancelled" | "retry_wait" | "needs_reconciliation" | "failed" | "blocked")
/**
 * Aperçu demandé.
 */
export type PreviewId = string
/**
 * Fichier exporté.
 */
export type ExportId = string
export type ExportState = ("pending" | "writing" | "verifying" | "published" | "skipped" | "cancelled" | "failed")
/**
 * Où en est un modèle (doc 06).
 */
export type ModelState = (("not_installed" | "downloading" | "self_testing" | "ready" | "failed") | "queued" | "paused" | "verifying" | "staged" | "quarantined" | "incompatible" | "blocked")
/**
 * Installation d'un modèle.
 */
export type ModelTaskId = string
/**
 * Verdict d'un contrôle.
 */
export type GuardId = string
/**
 * Modèle de nom : texte et jetons `{stem}`, `{preset}`, `{width}`, `{height}`, `{index}`.
 */
export type NameTemplate = string
export type ExtensionPartKind = ("style" | "workflow" | "table")
/**
 * Chemin relatif au dossier de travail d'un worker, séparé par `/`.
 */
export type RelativePath = string
export type GrantKind = ("file" | "folder")
/**
 * Défaut d'un graphe. Les six derniers viennent de ce que l'application sait calculer.
 */
export type GraphFault = (("repeated" | "one_input" | "no_export" | "unknown_output" | "unknown_input" | "repeated_link" | "types" | "taken" | "missing" | "tainted" | "cycle" | "no_control" | "order" | "mismatch" | "reference" | "profile" | "unused") | "several")
export type NodeId = string
/**
 * `use_conservative` : appliqué, mais plus doucement que demandé.
 */
export type PolicyAction = ("allow" | "deny" | "require_review" | "use_conservative")
export type ReviewDecision = ("accept" | "refuse")
export type GuardVerdict = ("PASS" | "REVIEW" | "REJECT")
/**
 * Pixels protégés : toute la photo, les personnes délimitées par un masque vérifié, ou
 * aucun parce que l'utilisateur a confirmé qu'il n'y a personne.
 */
export type ProtectedZone = ("whole" | "people" | "nobody")
/**
 * `develop` : la photo retouchée, à sa taille. `remote` : une photo confiée à un service
 * externe.
 */
export type JobKind = ("import" | "upscale" | "develop" | "export" | "analyze" | "relink" | "people" | "sheet" | "remote" | "benchmark")
export type LibraryLayout = ("grid" | "list")
export type TileSize = ("small" | "medium" | "large")
/**
 * Étiquette de droits (ADR-11).
 */
export type LicenseLabel = (("non_commercial" | "uncertain") | "free")
/**
 * Texte de licence complet.
 */
export type LongText = string
/**
 * Serveur d'outils externe.
 */
export type McpServerId = string
export type McpTransport = ({
kind: "http"
url: HttpsUrl
} | {
command: DisplayText
kind: "stdio"
})
export type ModelSource = ("catalog" | "import")
/**
 * Pourquoi l'application s'est connectée.
 */
export type NetworkPurpose = ("price" | "send" | "follow" | "receive" | "cancel" | "search" | "cost" | "tools" | "call")
export type Node = ({
id: NodeId
params: Empty
type: "INPUT"
} | {
id: NodeId
params: Empty
type: "PROBE"
} | {
id: NodeId
params: Empty
type: "DECODE"
} | {
id: NodeId
params: Empty
type: "RAW_DEVELOP"
} | {
id: NodeId
params: Empty
type: "ANALYZE"
} | {
id: NodeId
params: ProtectParams
type: "PROTECT"
} | {
id: NodeId
params: ColorParams
type: "COLOR"
} | {
id: NodeId
params: DenoiseParams
type: "CLASSIC_DENOISE"
} | {
id: NodeId
params: MaskEditParams
type: "MASK_EDIT"
} | {
id: NodeId
params: RemoveParams
type: "REMOVE"
} | {
id: NodeId
params: ResampleNodeParams
type: "RESAMPLE"
} | {
id: NodeId
params: EnhanceParams
type: "MODEL_ENHANCE"
} | {
id: NodeId
params: RestoreParams
type: "RESTORE"
} | {
id: NodeId
params: Empty
type: "COMPOSE"
} | {
id: NodeId
params: Empty
type: "QC"
} | {
id: NodeId
params: Empty
type: "REVIEW"
} | {
id: NodeId
params: ExportParams
type: "EXPORT"
} | {
id: NodeId
params: BranchParams
type: "BRANCH"
})
export type ResampleMode = "fidelity"
export type Operation = ({
operation: "image.probe"
params: Empty
} | {
operation: "image.decode"
params: DecodeParams
} | {
operation: "image.thumbnail"
params: ThumbnailParams
} | {
operation: "image.reduce"
params: ReduceParams
} | {
operation: "develop.thumbnail"
params: DevelopThumbnailParams
} | {
operation: "classic.resample"
params: ResampleParams
} | {
operation: "enhance.hide"
params: HideParams
} | {
operation: "enhance.blend"
params: BlendParams
} | {
operation: "preview.render"
params: PreviewParams
} | {
operation: "image.sample"
params: SampleParams
} | {
operation: "image.encode"
params: EncodeParams
} | {
operation: "image.profile"
params: Empty
})
export type ResampleKernel = ("lanczos3_clamped" | "area")
/**
 * Opérations du moteur photo.
 */
export type OperationName = ("image.probe" | "image.decode" | "image.thumbnail" | "image.reduce" | "develop.thumbnail" | "classic.resample" | "enhance.hide" | "enhance.blend" | "preview.render" | "image.sample" | "image.encode" | "image.profile")
export type PickerPurpose = ("import_files" | "import_folder" | "export_folder" | "search_folder" | "work_folder" | "backup_folder" | "colour_tables" | "colour_profiles" | "styles" | "workflows" | "model_file" | "update_file" | "watermark" | "extension")
export type PixelFormat = "rgba8-srgb"
export type PresetOrigin = ("builtin" | "user")
/**
 * Unité facturée par le service. `other` : l'application ne sait pas en déduire un coût.
 */
export type PriceUnit = ("megapixel" | "image" | "other")
/**
 * Ce que devient une couleur que l'appareil ne sait pas rendre.
 */
export type ProofIntent = ("relative" | "perceptual")
export type ProviderChange = ({
allowed: boolean
kind: "online"
} | {
kind: "budget"
monthlyMicros: number
} | {
kind: "key"
providerId: Slug
})
/**
 * `check` : demander au service ce qu'il a reçu. `abandon` : ne plus chercher.
 */
export type ReconcileAction = ("check" | "abandon")
/**
 * Où en est un envoi. `sending` : la demande part ; coupée là, elle devient `unknown`.
 */
export type RemoteState = ("ready" | "sending" | "sent" | "fetched" | "done" | "unknown" | "failed" | "cancelled")
/**
 * Travaux visés par une demande : un seul, tout un lot, ou toute la file.
 */
export type QueueScope = ({
expectedVersion: number
jobId: JobId
kind: "job"
} | {
batchId: BatchId
kind: "batch"
} | {
kind: "all"
})
/**
 * Raison d'une étape. `variant` : première étape d'une variante, ou de ce qui suit le mode
 * Documentaire, dont l'étape reste telle quelle dans l'historique.
 */
export type RecipeStepKind = ("edit" | "mode" | "variant")
/**
 * Partie d'une retouche à reporter sur d'autres photos.
 */
export type RecipePart = ("light" | "color" | "curves" | "detail" | "effects" | "frame" | "masks" | "repairs")
export type SpreadSource = ({
intensity: Unit
kind: "preset"
presetId: Slug
} | {
assetId: AssetId
kind: "photo"
/**
 * @minItems 1
 * @maxItems 8
 */
parts: RecipePart[]
/**
 * Étape copiée. `null` : la retouche courante.
 */
revisionId?: (RevisionId | null)
} | {
adjustments: Adjustments
kind: "settings"
/**
 * @minItems 1
 * @maxItems 8
 */
parts: RecipePart[]
} | {
kind: "suggestions"
} | {
assetId: AssetId
kind: "match"
})
/**
 * Ce que l'assistant a vu.
 */
export type SuggestionKind = ("dark" | "pale" | "burnt" | "blocked" | "flat" | "tinted" | "noisy" | "soft" | "blurry" | "small")
export type SettingsSection = ("display" | "library" | "resources" | "export" | "backup")
export type StepState = ("runs" | "skipped" | "unavailable" | "may_wait")
/**
 * Taille du texte et des boutons, en plus de l'échelle de Windows.
 */
export type TextSize = ("usual" | "large" | "larger" | "largest")
/**
 * Variante d'une photo.
 */
export type VariantId = string
export type WatermarkAnchor = ("top_left" | "top_right" | "bottom_left" | "bottom_right" | "center")
export type WatermarkContent = ({
bold: boolean
kind: "text"
/**
 * Blanc, ou noir.
 */
light: boolean
text: ShortName
} | {
kind: "picture"
name: DisplayText
})
/**
 * Du cœur vers le worker.
 */
export type WorkerCommand = ({
id: RequestId
jsonrpc: "2.0"
method: "hello"
params: HelloParams
} | {
id: RequestId
jsonrpc: "2.0"
method: "selfTest"
params: Empty
} | {
id: RequestId
jsonrpc: "2.0"
method: "run"
params: RunParams
} | {
jsonrpc: "2.0"
method: "cancel"
params: CancelParams
} | {
jsonrpc: "2.0"
method: "shutdown"
params: Empty
})
/**
 * Du worker vers le cœur.
 */
export type WorkerMessage = (WorkerSuccess | WorkerFailure | WorkerNotification)
export type WorkerResult = ({
buildHash: Sha256Hex
kind: "hello"
/**
 * @minItems 1
 * @maxItems 64
 */
operations: OperationName[]
protocolVersion: 1
runtimeId: Slug
} | {
/**
 * @maxItems 64
 */
failedChecks: Slug[]
kind: "self_test"
passed: boolean
} | {
info: ProbeInfo
kind: "probe"
metrics: WorkerMetrics
} | {
kind: "file"
metrics: WorkerMetrics
path: RelativePath
/**
 * Empreinte SHA-256, en hexadécimal minuscule.
 */
sha256: string
size: PixelSize
/**
 * @maxItems 32
 */
warningKeys: MessageKey[]
} | {
dose: Dose
kind: "blended"
metrics: WorkerMetrics
path: RelativePath
sha256: Sha256Hex
size: PixelSize
} | {
kind: "thumbnail"
measured: PhotoMetrics
metrics: WorkerMetrics
path: RelativePath
sha256: Sha256Hex
size: PixelSize
/**
 * @maxItems 32
 */
warningKeys: MessageKey[]
} | {
kind: "profile"
metrics: WorkerMetrics
name?: (DisplayText | null)
} | {
/**
 * Fraction entre 0 et 1.
 */
burnt: number
/**
 * @minItems 3
 * @maxItems 3
 */
colour: number[]
/**
 * Fraction entre 0 et 1.
 */
covered: number
kind: "sample"
metrics: WorkerMetrics
} | {
format: PixelFormat
generation: number
kind: "preview_frame"
metrics: WorkerMetrics
payloadBytes: number
size: PixelSize
})
/**
 * Message sans réponse attendue.
 */
export type WorkerNotification = ({
jsonrpc: "2.0"
method: "progress"
params: WorkerProgress
} | {
jsonrpc: "2.0"
method: "heartbeat"
params: WorkerHeartbeat
})

/**
 * Réglages non destructifs. Un champ absent est neutre.
 */
export interface Adjustments {
auto_exposure_max_ev?: (AutoExposureEv | null)
blacks?: (Percent | null)
chromatic_aberration?: (boolean | null)
contrast?: (Percent | null)
crop?: (CropRect | null)
curve_blue?: (Curve | null)
curve_green?: (Curve | null)
curve_luma?: (Curve | null)
curve_red?: (Curve | null)
deblock?: (Unit | null)
deblur?: (Unit | null)
dehaze?: (Unit | null)
denoise_chroma?: (Unit | null)
denoise_luma?: (Unit | null)
exposure_ev?: (ExposureEv | null)
flip_horizontal?: (boolean | null)
grain?: (Grain | null)
highlights?: (Percent | null)
hot_pixels?: (boolean | null)
hsl?: (Hsl | null)
local_contrast?: (Percent | null)
lut?: (LutUse | null)
masks?: (Masks | null)
/**
 * Efface les vagues de couleur d'un tissu ou d'un écran photographiés.
 */
moire?: (Unit | null)
monochrome?: (Monochrome | null)
perspective?: (Perspective | null)
repairs?: (Repairs | null)
rotation_deg?: (Degrees | null)
saturation?: (Percent | null)
shadows?: (Percent | null)
sharpen_amount?: (Unit | null)
sharpen_radius_px?: (RadiusPx | null)
sharpen_threshold?: (Unit | null)
split_tone?: (SplitTone | null)
/**
 * RAW seulement.
 */
temperature_kelvin?: (Kelvin | null)
/**
 * Images déjà développées : décalage relatif, neutre à 0.
 */
temperature_shift?: (Percent | null)
tint?: (Percent | null)
vibrance?: (Percent | null)
vignette?: (Unit | null)
whites?: (Percent | null)
}
/**
 * Recadrage en fractions de l'image redressée.
 */
export interface CropRect {
height: Unit
width: Unit
x: Unit
y: Unit
}
/**
 * Grain créatif. La graine rend le résultat reproductible.
 */
export interface Grain {
amount: Unit
seed: number
}
/**
 * Huit secteurs de couleur.
 */
export interface Hsl {
aqua?: HslBand
blue?: HslBand1
green?: HslBand2
magenta?: HslBand3
orange?: HslBand4
purple?: HslBand5
red?: HslBand6
yellow?: HslBand7
}
export interface HslBand {
hue?: (Degrees | null)
luminance?: (Percent | null)
saturation?: (Percent | null)
}
export interface HslBand1 {
hue?: (Degrees | null)
luminance?: (Percent | null)
saturation?: (Percent | null)
}
export interface HslBand2 {
hue?: (Degrees | null)
luminance?: (Percent | null)
saturation?: (Percent | null)
}
export interface HslBand3 {
hue?: (Degrees | null)
luminance?: (Percent | null)
saturation?: (Percent | null)
}
export interface HslBand4 {
hue?: (Degrees | null)
luminance?: (Percent | null)
saturation?: (Percent | null)
}
export interface HslBand5 {
hue?: (Degrees | null)
luminance?: (Percent | null)
saturation?: (Percent | null)
}
export interface HslBand6 {
hue?: (Degrees | null)
luminance?: (Percent | null)
saturation?: (Percent | null)
}
export interface HslBand7 {
hue?: (Degrees | null)
luminance?: (Percent | null)
saturation?: (Percent | null)
}
export interface LutUse {
amount: Unit
profile_id: ColorProfileId
}
export interface Mask {
adjustments: LocalAdjustments
/**
 * Masque gardé mais sans effet.
 */
disabled: boolean
/**
 * Absent : la zone est seulement retouchée.
 */
fill?: (Fill | null)
invert: boolean
shape: MaskShape
}
/**
 * Lumière et couleur d'une zone : classe A seulement.
 */
export interface LocalAdjustments {
contrast?: (Percent | null)
exposure_ev?: (ExposureEv | null)
highlights?: (Percent | null)
saturation?: (Percent | null)
shadows?: (Percent | null)
temperature_shift?: (Percent | null)
tint?: (Percent | null)
}
/**
 * Trait de pinceau. Le rayon est une fraction du grand côté.
 */
export interface Stroke {
erase: boolean
/**
 * Fraction entre 0 et 1.
 */
feather: number
/**
 * @minItems 1
 * @maxItems 2000
 */
points: Position[]
radius: number
}
export interface Monochrome {
blue: ChannelWeight
green: ChannelWeight
red: ChannelWeight
}
/**
 * Redressement des lignes fuyantes.
 */
export interface Perspective {
horizontal?: number
vertical?: number
}
/**
 * Trait qui remplace une poussière, une rayure ou un détail par un autre endroit de la même
 * photo. Toujours posé à la main (doc 19, classe E).
 */
export interface Repair {
/**
 * Gardée mais sans effet.
 */
disabled: boolean
/**
 * Fraction entre 0 et 1.
 */
feather: number
kind: RepairKind
opacity: Unit
/**
 * @minItems 1
 * @maxItems 2000
 */
points: Position[]
/**
 * Fraction du grand côté.
 */
radius: number
/**
 * Où prendre la matière. `null` : l'endroit proche qui ressemble le plus est cherché.
 */
source?: (Offset | null)
}
export interface SplitTone {
balance: Percent
highlights: ToneTint
shadows: ToneTint
}
export interface ToneTint {
hue: HueDegrees
saturation: ToneSaturation
}
export interface ApiError {
code: ErrorCode
messageKey: MessageKey
retryable: boolean
safeDetails?: {
[k: string]: SafeValue
}
}
/**
 * Réponse en échec à une commande.
 */
export interface ApiFailure {
correlationId: CorrelationId
error: ApiError
ok: false
protocolVersion: 1
}
export interface ArtifactRef {
artifactId: ArtifactId
revisionId: RevisionId
sha256: Sha256Hex
size: PixelSize
}
/**
 * Dimensions d'une image, en pixels.
 */
export interface PixelSize {
height: number
width: number
}
export interface AssetAnalyzeRequest {
/**
 * Vide : toutes les photos pas encore analysées.
 * 
 * @maxItems 10000
 */
assetIds: AssetId[]
}
/**
 * Un champ `null` reste comme il est.
 */
export interface AssetAnnotateRequest {
/**
 * @minItems 1
 * @maxItems 10000
 */
assetIds: AssetId[]
flag?: (AssetFlag | null)
note?: (NoteText | null)
rating?: (number | null)
}
export interface AssetCollectionsRequest {
/**
 * @minItems 1
 * @maxItems 10000
 */
assetIds: AssetId[]
collectionId: CollectionId
/**
 * Dedans ou dehors.
 */
member: boolean
}
export interface AssetDetail {
/**
 * `null` tant que la photo n'est pas analysée.
 */
analysis?: (PhotoAnalysis | null)
bitDepth: BitDepth
currentRevisionId?: (RevisionId | null)
/**
 * Orientation EXIF d'origine, de 1 à 8.
 */
exifOrientation: number
hasAlpha: boolean
hasGps: boolean
/**
 * `null` : aucun profil, sRGB supposé et annoncé.
 */
iccName?: (DisplayText | null)
identityMode: IdentityMode
/**
 * Un même contenu peut exister à plusieurs endroits.
 * 
 * @maxItems 100
 */
places: AssetPlace[]
sha256: Sha256Hex
summary: AssetSummary
}
export interface PhotoAnalysis {
black: Unit
brightness: Unit
/**
 * `null` si l'image n'a aucun détail à juger.
 */
sharpness?: (Unit | null)
white: Unit
}
/**
 * Emplacement d'un original, sans son chemin.
 */
export interface AssetPlace {
available: boolean
fileName: DisplayText
folderName: DisplayText
}
export interface AssetSummary {
assetId: AssetId
camera?: (DisplayText | null)
coverage: CoverageState
/**
 * Vrai si la photo a une retouche.
 */
edited: boolean
/**
 * Taille du dernier agrandissement réussi.
 */
enlargedTo?: (PixelSize | null)
fileBytes: number
fileName: DisplayText
flag: AssetFlag
importedAt: Timestamp
mediaType: MediaType
rating: number
/**
 * Remarques de l'analyse. Vide si rien à signaler ou pas encore analysée.
 * 
 * @maxItems 3
 */
signals: PhotoSignal[]
size: PixelSize1
status: AssetStatus
/**
 * Heure de l'appareil, sans fuseau.
 */
takenAt?: (PhotoDate | null)
/**
 * Change avec la vignette.
 */
thumbVersion: number
}
/**
 * Dimensions d'une image, en pixels.
 */
export interface PixelSize1 {
height: number
width: number
}
export interface AssetGetRequest {
assetId: AssetId
}
export interface AssetIdsRequest {
/**
 * @minItems 1
 * @maxItems 10000
 */
assetIds: AssetId[]
}
export interface AssetImportRequest {
/**
 * @minItems 1
 * @maxItems 10000
 */
grantIds: GrantId[]
/**
 * Projet qui reçoit les photos, déjà connues ou nouvelles.
 */
projectId?: (ProjectId | null)
recursive: boolean
}
export interface AssetListRequest {
descending: boolean
limit: number
/**
 * Rang de la première photo voulue.
 */
offset: number
query: AssetQuery
sort: AssetSort
}
/**
 * Critères réunis par « et ». Un album dynamique est une demande enregistrée.
 */
export interface AssetQuery {
collectionId?: (CollectionId | null)
/**
 * Vide : tous les choix.
 * 
 * @maxItems 3
 */
flags: AssetFlag[]
/**
 * Ce dossier et ses sous-dossiers.
 */
folderId?: (FolderId | null)
mediaType?: (MediaType | null)
minRating: number
projectId?: (ProjectId | null)
/**
 * Vide : sans condition ; sinon, au moins une de ces remarques.
 * 
 * @maxItems 3
 */
signals: PhotoSignal[]
/**
 * La photo porte toutes ces étiquettes.
 * 
 * @maxItems 16
 */
tagIds: TagId[]
/**
 * Mots cherchés dans le nom, les dossiers, les étiquettes, la note et l'appareil.
 */
text: string
view: LibraryView
}
export interface AssetListResponse {
/**
 * @maxItems 200
 */
items: AssetSummary[]
total: number
}
export interface AssetProjectsRequest {
/**
 * @minItems 1
 * @maxItems 10000
 */
assetIds: AssetId[]
member: boolean
projectId: ProjectId
}
/**
 * Cherche les originaux déplacés dans les dossiers choisis, par leur contenu.
 */
export interface AssetRelinkRequest {
/**
 * Vide : toutes les photos introuvables.
 * 
 * @maxItems 10000
 */
assetIds: AssetId[]
/**
 * @minItems 1
 * @maxItems 100
 */
grantIds: GrantId[]
}
/**
 * Identifiants seuls : « Tout sélectionner », ou une plage de la grille.
 */
export interface AssetSelectRequest {
descending: boolean
limit: number
offset: number
query: AssetQuery
sort: AssetSort
}
export interface AssetSelectResponse {
/**
 * @maxItems 10000
 */
assetIds: AssetId[]
total: number
}
export interface AssetTagsRequest {
/**
 * Créées si elles n'existent pas.
 * 
 * @maxItems 32
 */
add: ShortName[]
/**
 * @minItems 1
 * @maxItems 10000
 */
assetIds: AssetId[]
/**
 * @maxItems 32
 */
remove: TagId[]
}
export interface Backup {
appVersion: DisplayText
backupId: BackupId
createdAt: Timestamp
kind: BackupKind
photoCount: number
projectCount: number
schemaVersion: number
sha256: Sha256Hex
sizeBytes: number
}
export interface BackupCreateRequest {
/**
 * `null` : à côté du catalogue.
 */
destinationGrantId?: (GrantId | null)
}
export interface BackupListResponse {
/**
 * @maxItems 200
 */
items: Backup[]
}
/**
 * Une copie de la liste, ou le dossier d'une copie choisi par l'utilisateur. Une boîte de
 * Windows demande l'accord.
 */
export interface BackupRestoreRequest {
backupId?: (BackupId | null)
grantId?: (GrantId | null)
}
/**
 * `true` : la copie est prête et prendra la place du catalogue à la prochaine ouverture du
 * cœur.
 */
export interface BackupRestoreResponse {
accepted: boolean
}
export interface BackupRevealRequest {
backupId: BackupId
}
export interface BackupSettings {
/**
 * Une copie par jour d'utilisation.
 */
daily: boolean
/**
 * Copies automatiques gardées.
 */
keep: number
}
/**
 * Une copie de la liste, ou le dossier d'une copie choisi par l'utilisateur.
 */
export interface BackupVerifyRequest {
backupId?: (BackupId | null)
grantId?: (GrantId | null)
}
/**
 * Simulation : rien n'est restauré.
 */
export interface BackupVerifyResponse {
backup?: (Backup | null)
intact: boolean
/**
 * Photos de la copie absentes du catalogue actuel.
 */
onlyInBackup: number
/**
 * Photos du catalogue actuel absentes de la copie.
 */
onlyNow: number
/**
 * Pourquoi la copie est refusée.
 */
reasonKey?: (MessageKey | null)
}
export interface BatchPlanRequest {
/**
 * @minItems 1
 * @maxItems 10000
 */
assetIds: AssetId[]
/**
 * Taille du maître ; `null` : taille d'origine.
 */
dimension?: (DimensionSpec | null)
/**
 * `null` : méthode classique seule.
 */
enhance?: (EnhanceRequest | null)
/**
 * Dossier des fichiers d'un enchaînement ; `null` pour un agrandissement seul.
 */
folderGrantId?: (GrantId | null)
upscaleOnly: boolean
workflow: WorkflowRef
}
/**
 * Détail ajouté par un modèle appris, loin des personnes seulement (ADR-06). Le cœur
 * décide photo par photo : sans certitude sur les personnes, il garde la méthode
 * classique et dit pourquoi.
 */
export interface EnhanceRequest {
/**
 * Modèle ajouté par l'utilisateur ; `null` : celui de l'application.
 */
model?: (Slug | null)
/**
 * Se passe de la puce graphique, plus lentement.
 */
processorOnly: boolean
/**
 * Fraction entre 0 et 1.
 */
strength: number
}
export interface WorkflowRef {
version: number
workflowId: Slug
}
export interface BatchPlanResponse {
diskBytes: number
/**
 * `null` tant qu'aucun travail comparable n'a été mesuré.
 */
durationMs?: (number | null)
jobCount: number
/**
 * Taille exacte du résultat, s'il n'y a qu'une photo.
 */
outputSize?: (PixelSize | null)
planHash: Sha256Hex
planId: PlanId
/**
 * @maxItems 64
 */
warnings: PlanWarning[]
}
export interface PlanWarning {
count: number
messageKey: MessageKey
}
export interface BatchReport {
batchId: BatchId
cancelled: number
completed: number
createdAt: Timestamp
/**
 * Photos agrandies avec un détail appris.
 */
enhanced: number
failed: number
files: number
needsReview: number
pixels: number
total: number
updatedAt: Timestamp
workMs: number
}
/**
 * Bilan d'un lot. `work_ms` additionne le temps de chaque photo.
 */
export interface BatchReportRequest {
batchId: BatchId
}
export interface BatchSaveReportRequest {
batchId: BatchId
destinationGrantId: GrantId
format: ReportFormat
language: Language
}
export interface BatchSaveReportResponse {
fileName: DisplayText
}
export interface BatchStartRequest {
/**
 * @maxItems 16
 */
consentIds: ConsentId[]
planHash: Sha256Hex
planId: PlanId
}
export interface BatchStartResponse {
batchId: BatchId
/**
 * Pour annuler d'un coup les retouches d'un enchaînement.
 */
changeId?: (ChangeId | null)
/**
 * @minItems 1
 * @maxItems 10000
 */
jobIds: JobId[]
}
export interface BatchStateChanged {
batchId: BatchId
cancelled: number
completed: number
failed: number
needsReview: number
total: number
}
export interface BenchmarkPart {
chip?: (DisplayText | null)
/**
 * `null` : non mesuré, et `reasonKey` dit pourquoi.
 */
elapsedMs?: (number | null)
reasonKey?: (MessageKey | null)
size: PixelSize
task: BenchmarkTask
}
export interface BenchmarkRequest {
/**
 * Faux : relire seulement les mesures déjà faites.
 */
run: boolean
}
export interface BenchmarkResponse {
/**
 * Mesure lancée ou en cours.
 */
jobId?: (JobId | null)
/**
 * @maxItems 20
 */
runs: BenchmarkRun[]
}
export interface BenchmarkRun {
appVersion: DisplayText
at: Timestamp
cpuName: DisplayText
/**
 * @maxItems 8
 */
parts: BenchmarkPart[]
}
/**
 * Agrandit la photo par la méthode classique, puis y ajoute, loin des personnes, le détail de
 * l'image apprise. Mêmes entrées que [`HideParams`], suivies de cette image.
 */
export interface BlendParams {
development: Development
guarded: boolean
/**
 * Fraction entre 0 et 1.
 */
strength: number
target: PixelSize
}
/**
 * Recette à appliquer à la photo décodée, première entrée. Suivent, dans cet ordre, la
 * table de couleurs `.cube` si la recette en utilise une, et le masque des personnes si
 * `people` est présent.
 */
export interface Development {
adjustments: Adjustments
/**
 * Recette des personnes délimitées par le masque : la même, avec moins de netteté, de
 * défloutage et de retouche locale. `null` : la recette vaut partout.
 */
people?: (Adjustments | null)
/**
 * Lumière notée par l'appareil ; RAW seulement.
 */
shotKelvin?: (number | null)
}
/**
 * Comparaison d'une mesure à un nombre. Une mesure inconnue active `unknown`.
 */
export interface BranchParams {
metric: MetricName
op: CompareOp
value: number
}
export interface Budget {
maxRamBytes: number
timeoutMs: number
}
export interface CancelParams {
requestId: RequestId
}
export interface Capabilities {
appVersion: DisplayText
cpuName: DisplayText
cpuThreads: number
/**
 * @maxItems 64
 */
formats: FormatSupport[]
freeDiskBytes: number
/**
 * @maxItems 16
 */
gpus: Gpu[]
/**
 * `fr` ou `en`.
 */
locale: string
osBuild: DisplayText
osName: DisplayText
protocolVersion: 1
ramBytes: number
}
export interface FormatSupport {
mediaType: MediaType
read: boolean
/**
 * Raison affichée si la lecture est impossible.
 */
reasonKey?: (MessageKey | null)
write: boolean
}
export interface Gpu {
name: DisplayText
vendor: GpuVendor
/**
 * `null` si Windows ne le dit pas.
 */
vramBytes?: (number | null)
}
export interface CatalogChanged {
revision: number
scope: CatalogScope
}
export interface CatalogModel {
/**
 * @maxItems 16
 */
credits: DisplayText[]
manifest: ModelManifest
name: LocalText
summary: LocalText
/**
 * Textes de licence de ce modèle.
 * 
 * @minItems 1
 * @maxItems 8
 */
texts: Slug[]
}
export interface ModelManifest {
artifact: ModelArtifact
capabilities: ModelCapabilities
compatibility: ModelCompatibility
kind: ModelKind
licenses: ModelLicenses
modelId: Slug
origin: ModelOrigin
release: ModelRelease
schemaVersion: 1
selfTest: ModelSelfTest
}
export interface ModelArtifact {
format: ModelFormat
sha256: Sha256Hex
sizeBytes: number
sourceUrl: HttpsUrl
}
export interface ModelCapabilities {
/**
 * @minItems 1
 * @maxItems 4
 */
channels: number[]
/**
 * @minItems 1
 * @maxItems 3
 */
identityModes: AllowedZone[]
inputColor: InputColor
inputRange: InputRange
maxTile: number
/**
 * C ou D (doc 19) ; `null` pour un modèle d'analyse.
 */
operationClass?: (OperationClass | null)
overlap: number
/**
 * Facteurs d'agrandissement ; vide si sans objet.
 * 
 * @maxItems 8
 */
scales: number[]
/**
 * Largeur et hauteur d'une tuile en sont des multiples. Égal à `maxTile` : le modèle
 * n'accepte que cette taille.
 */
tileMultiple: number
}
export interface ModelCompatibility {
minRamMb?: (number | null)
minVramMb?: (number | null)
/**
 * @minItems 1
 * @maxItems 4
 */
os: TargetOs[]
/**
 * @minItems 1
 * @maxItems 8
 */
providers: Provider2[]
runtimePack: string
}
export interface ModelLicenses {
code: DisplayText
commercialUse: Right
redistribution: Right
source: HttpsUrl
weights: DisplayText
}
export interface ModelOrigin {
publisher: DisplayText
revision: string
/**
 * Signature détachée du catalogue ; `null` avant signature.
 */
signature?: (DisplayText | null)
}
export interface ModelSelfTest {
fixtureId: Slug
toleranceProfile: Slug
}
export interface LocalText {
en: DisplayText
fr: DisplayText
}
/**
 * Résultat d'un rangement.
 */
export interface ChangeReceipt {
/**
 * À rendre à `library.undo` ; `null` si rien n'a changé ou si c'est définitif.
 */
changeId?: (ChangeId | null)
/**
 * Photos réellement modifiées.
 */
changed: number
}
/**
 * Puce qui a réellement calculé.
 */
export interface Chip {
kind: ChipKind
/**
 * Fabricant, tel que Windows le donne.
 */
maker?: (DisplayText | null)
}
export interface Cohort {
cohortId: CohortId
/**
 * Arrangée à la main : le calcul n'y touche plus.
 */
manual: boolean
/**
 * @minItems 2
 * @maxItems 200
 */
members: CohortMember[]
referenceId: AssetId
/**
 * Change dès que la composition ou la référence change.
 */
version: number
}
export interface CohortMember {
/**
 * `null` si l'une des deux photos n'a pas été mesurée.
 */
gap?: (CohortGap | null)
photo: AssetSummary
}
/**
 * Écart d'une photo avec la référence, d'après leurs mesures.
 */
export interface CohortGap {
/**
 * En indices de lumination ; négatif : plus sombre.
 */
exposure: number
/**
 * De -100, plus froide, à 100, plus chaude.
 */
warmth: number
}
export interface CohortListRequest {
limit: number
offset: number
projectId?: (ProjectId | null)
}
export interface CohortListResponse {
/**
 * @maxItems 5
 */
items: Cohort[]
/**
 * Nombre de scènes.
 */
total: number
/**
 * Photos sans date de prise de vue : elles ne se regroupent pas toutes seules.
 */
undated: number
}
export interface CohortMergeRequest {
cohortId: CohortId
expectedVersion: number
/**
 * Scène qui rejoint la première.
 */
otherId: string
otherVersion: number
projectId?: (ProjectId | null)
}
export interface CohortReferenceRequest {
assetId: AssetId
cohortId: CohortId
expectedVersion: number
projectId?: (ProjectId | null)
}
/**
 * Met ces photos dans une scène à part.
 */
export interface CohortSplitRequest {
/**
 * @minItems 1
 * @maxItems 200
 */
assetIds: AssetId[]
cohortId: CohortId
expectedVersion: number
projectId?: (ProjectId | null)
}
export interface Collection {
collectionId: CollectionId
kind: CollectionKind
name: ShortName
photoCount: number
/**
 * `null` : visible dans tous les projets.
 */
projectId?: (ProjectId | null)
/**
 * Critères d'un album dynamique.
 */
query?: (AssetQuery | null)
version: number
}
export interface CollectionCount {
collectionId: CollectionId
count: number
}
export interface CollectionCreateRequest {
name: ShortName
projectId?: (ProjectId | null)
/**
 * `null` : album rempli à la main.
 */
query?: (AssetQuery | null)
}
export interface CollectionRemoveRequest {
collectionId: CollectionId
expectedVersion: number
}
export interface CollectionUpdateRequest {
collectionId: CollectionId
expectedVersion: number
name: ShortName
/**
 * Remplace les critères d'un album dynamique ; `null` les garde.
 */
query?: (AssetQuery | null)
}
export interface ColorParams {
adjustments?: (Adjustments | null)
preset?: (Slug | null)
}
export interface CompareItem {
artifact: ArtifactRef
transform: CompareTransform
}
/**
 * Passage des pixels de la photo, cadrée comme le résultat, à ceux du résultat.
 */
export interface CompareTransform {
offsetX: number
offsetY: number
scaleX: number
scaleY: number
}
export interface CompareResolveRequest {
/**
 * @minItems 1
 * @maxItems 4
 */
artifactIds: ArtifactId[]
assetId: AssetId
}
export interface CompareResolveResponse {
/**
 * @maxItems 4
 */
items: CompareItem[]
}
export interface Consent {
assetId: AssetId
consentId: ConsentId
createdAt: Timestamp
endpoint: DisplayText
expiresAt: Timestamp
maxMicros: number
/**
 * Empreinte SHA-256, en hexadécimal minuscule.
 */
photoSha256: string
planHash: Sha256Hex
providerId: Slug
recipeSha256: Sha256Hex
revokedAt?: (Timestamp | null)
usedAt?: (Timestamp | null)
}
export interface ConsentCreateRequest {
planHash: Sha256Hex
planId: PlanId
}
export interface ConsentCreateResponse {
/**
 * `null` : l'utilisateur a refusé.
 */
consent?: (Consent | null)
}
export interface ConsentListResponse {
/**
 * @maxItems 200
 */
items: Consent[]
}
export interface ConsentRevokeRequest {
consentId: ConsentId
}
export interface CostLine {
actualMicros?: (number | null)
at: Timestamp
estimateMicros?: (number | null)
providerId: Slug
reservedMicros: number
state: CostState
taskId: RemoteTaskId
}
export interface CostListRequest {
cursor?: (Cursor | null)
limit: number
/**
 * `null` : le mois en cours.
 */
month?: (CalendarMonth | null)
}
export interface CostListResponse {
actualMicros: number
estimatedMicros: number
/**
 * @maxItems 200
 */
items: CostLine[]
month: CalendarMonth
nextCursor?: (Cursor | null)
reservedMicros: number
unknownMicros: number
}
export interface CoverageConfirmRequest {
/**
 * Zones ajoutées à celles de l'application. Avec `zones`, et pour une seule photo.
 * 
 * @maxItems 100
 */
added: HeadZone[]
answer: CoverageAnswer
/**
 * @minItems 1
 * @maxItems 10000
 */
assetIds: AssetId[]
}
/**
 * Tête montrée à la main : une ellipse, en fractions de la photo entière et redressée.
 */
export interface HeadZone {
halfHeight: number
/**
 * Demi-largeur et demi-hauteur, en part du grand côté de la photo.
 */
halfWidth: number
x: number
y: number
}
export interface CoverageConfirmResponse {
/**
 * Réglages ramenés, quand la demande ne porte que sur une photo.
 * 
 * @maxItems 64
 */
changes: RecipeChange[]
count: number
/**
 * Premières photos seulement ; `count` est exact.
 * 
 * @maxItems 200
 */
items: CoverageItem[]
/**
 * Photos dont la retouche a dû être ramenée aux bornes.
 */
limited: number
/**
 * Photos laissées telles quelles : l'application y a vu quelqu'un, ou n'a aucune
 * zone à confirmer. Elles se règlent une par une.
 */
skipped: number
}
/**
 * Réglage ramené à la borne permise.
 */
export interface RecipeChange {
asked: number
kept: number
key: MessageKey
}
export interface CoverageItem {
assetId: AssetId
confirmedAt?: (Timestamp | null)
/**
 * Pourquoi la photo est incertaine, en clés de texte.
 * 
 * @maxItems 16
 */
reasonKeys: MessageKey[]
/**
 * Faux tant que l'application n'a pas regardé la photo.
 */
searched: boolean
state: CoverageState
}
export interface CoverageGetRequest {
/**
 * @minItems 1
 * @maxItems 200
 */
assetIds: AssetId[]
}
export interface CoverageGetResponse {
/**
 * @maxItems 200
 */
items: CoverageItem[]
}
/**
 * Vide : toutes les photos qui n'ont pas encore été regardées. Sinon, celles-ci le sont
 * de nouveau.
 */
export interface CoverageSearchRequest {
/**
 * @maxItems 10000
 */
assetIds: AssetId[]
}
/**
 * `null` : il ne reste rien à regarder.
 */
export interface CoverageSearchResponse {
jobId?: (JobId | null)
}
export interface CoverageZonesResponse {
/**
 * @maxItems 100
 */
added: HeadZone[]
/**
 * Zones trouvées ou confirmées. `null` : rien n'a été trouvé.
 */
map?: (ZoneMap | null)
}
/**
 * Carte de ce qui est protégé, une valeur de 0 à 255 par cellule, ligne par ligne.
 */
export interface ZoneMap {
/**
 * En base 64.
 */
cells: string
height: number
width: number
}
export interface DecodeParams {
/**
 * Garde les valeurs du fichier, sans orientation ni couleur : relecture d'un export.
 */
keepEncoded: boolean
/**
 * Au-delà, l'image est refusée avant toute allocation.
 */
maxPixels: number
}
export interface DenoiseParams {
chroma: Unit
luma: Unit
}
/**
 * Vignette JPEG de la photo retouchée, à partir de la photo décodée.
 */
export interface DevelopThumbnailParams {
development: Development
longEdge: number
}
/**
 * `null` : texte à relire. Un dossier : enregistre exactement le dernier texte relu.
 */
export interface DiagnosticsExportRequest {
grantId?: (GrantId | null)
}
export interface DiagnosticsExportResponse {
fileName?: (DisplayText | null)
text: string
}
export interface DisplaySettings {
backdrop: Backdrop
detail: DetailLevel
language: Language
/**
 * Raccourcis d'une seule touche. Faux : les lettres et les chiffres ne font rien hors d'un champ.
 */
letters?: boolean
motion: Motion
/**
 * Taille du texte et des boutons, en plus de l'échelle de Windows.
 */
textSize?: ("usual" | "large" | "larger" | "largest")
theme: Theme
}
/**
 * Dosage retenu par le moteur photo. Le cœur le rejoue avant de l'accepter.
 */
export interface Dose {
/**
 * Écart type du grain ajouté au décor, en valeurs perçues.
 */
grain: number
/**
 * Netteté du décor juste autour des personnes, rapportée à la référence. `null` : personne,
 * ou trop peu de décor pour la mesurer.
 */
seam?: (number | null)
/**
 * Vingtièmes du dosage le plus fort admis. Zéro : le résultat est la référence classique.
 */
step: number
}
export interface DuplicateGroup {
/**
 * Une seule photo pour des copies exactes. La première est la meilleure.
 * 
 * @minItems 1
 * @maxItems 100
 */
assets: AssetSummary[]
kind: DuplicateKind
/**
 * Endroits d'une copie exacte ; vide sinon.
 * 
 * @maxItems 100
 */
places: AssetPlace[]
}
export interface DuplicatesListRequest {
kind: DuplicateKind
limit: number
offset: number
projectId?: (ProjectId | null)
}
export interface DuplicatesListResponse {
/**
 * @maxItems 50
 */
items: DuplicateGroup[]
/**
 * Nombre de groupes.
 */
total: number
}
export interface Edge {
from: PortRef
to: PortRef
}
/**
 * Objet vide.
 */
export interface Empty {

}
export interface EncodeParams {
rendition: RenditionSpec
/**
 * Étoiles données dans la bibliothèque, écrites avec la légende. 0 : rien n'est écrit.
 */
stars?: number
}
/**
 * Un rendu demandé. Chaque rendu reçoit son propre contrôle (doc 05).
 */
export interface RenditionSpec {
bitDepth: BitDepth
color: OutputColor
/**
 * `null` : taille du maître.
 */
dimension?: (DimensionSpec | null)
format: OutputFormat
metadata: MetadataPolicy
/**
 * JPEG et WebP seulement. WebP sans qualité : sans perte.
 */
quality?: (number | null)
upscaleOnly: boolean
watermarkId?: (WatermarkId | null)
}
export interface EnhanceParams {
detailStrength: DetailStrength
dimension: DimensionSpec
ifUnavailable: IfUnavailable
upscaleOnly: boolean
}
/**
 * Compteurs exacts, ou `null`. Jamais de pourcentage estimé.
 */
export interface JobProgress {
done?: (number | null)
etaMs?: (number | null)
jobId: JobId
phase: JobPhase
total?: (number | null)
}
export interface JobStateChanged {
errorCode?: (ErrorCode | null)
jobId: JobId
state: JobState
version: number
}
/**
 * En-tête seulement : les pixels sont dans la mémoire partagée (ADR-01).
 */
export interface PreviewReady {
/**
 * Début des pixels dans la mémoire partagée : 4 octets par pixel, sRGB.
 */
bufferOffset: number
elapsedUs: number
generation: number
previewId: PreviewId
size: PixelSize
}
export interface PreviewFailed {
errorCode: ErrorCode
generation: number
previewId: PreviewId
}
export interface ReviewRequired {
artifactId: ArtifactId
jobId: JobId
reasonKey: MessageKey
}
export interface ExportStateChanged {
errorCode?: (ErrorCode | null)
exportId: ExportId
state: ExportState
}
/**
 * Événement `model.state`. Des octets comptés, jamais un pourcentage estimé.
 */
export interface ModelStateChanged {
bytesDone: number
bytesTotal: number
errorKey?: (MessageKey | null)
model: ModelRef
state: ModelState
/**
 * `null` hors installation.
 */
taskId?: (ModelTaskId | null)
}
/**
 * Une version précise d'un modèle.
 */
export interface ModelRef {
modelId: Slug
release: ModelRelease
}
export interface StorageWarning {
freeBytes: number
requiredBytes: number
}
/**
 * Événement et son enveloppe. `seq` croît sans trou : un saut impose une relecture.
 */
export interface EventMessage {
body: EventBody
correlationId: CorrelationId
protocolVersion: 1
seq: number
}
export interface ExportCancelRequest {
exportId: ExportId
}
export interface ExportListRequest {
cursor?: (Cursor | null)
jobId?: (JobId | null)
limit: number
}
export interface ExportListResponse {
/**
 * @maxItems 200
 */
items: ExportSummary[]
nextCursor?: (Cursor | null)
}
export interface ExportSummary {
artifactId: ArtifactId
errorCode?: (ErrorCode | null)
exportId: ExportId
fileName: DisplayText
guardId?: (GuardId | null)
jobId: JobId
publishedAt?: (Timestamp | null)
sha256?: (Sha256Hex | null)
size: PixelSize
state: ExportState
}
export interface ExportParams {
profile: Slug
}
export interface ExportPlanItem {
alreadyExists: boolean
artifactId: ArtifactId
estimatedBytes?: (number | null)
fileName: DisplayText
/**
 * Renseigné si ce rendu ne sera pas produit.
 */
refusedKey?: (MessageKey | null)
/**
 * Rang du rendu dans la demande.
 */
rendition: number
size: PixelSize
}
export interface ExportPlanRequest {
/**
 * @minItems 1
 * @maxItems 10000
 */
artifactIds: ArtifactId[]
destinationGrantId: GrantId
nameTemplate: NameTemplate
/**
 * Écrit aussi, à côté de chaque fichier, son rapport de provenance en JSON.
 */
provenance?: boolean
/**
 * @minItems 1
 * @maxItems 16
 */
renditions: RenditionSpec[]
}
export interface ExportPlanResponse {
/**
 * Premiers fichiers du plan ; `total` donne le nombre exact.
 * Les rendus refusés viennent en tête.
 * 
 * @maxItems 200
 */
items: ExportPlanItem[]
planHash: Sha256Hex
planId: PlanId
/**
 * Rendus qui ne seront pas produits, parmi `total`.
 */
refused: number
total: number
}
/**
 * Montre un fichier exporté dans l'Explorateur de Windows.
 */
export interface ExportRevealRequest {
exportId: ExportId
}
/**
 * Choix proposés à l'ouverture du panneau d'export.
 */
export interface ExportSettings {
/**
 * Bits par canal.
 */
bitDepth: (8 | 16)
collision: CollisionPolicy
color: OutputColor
format: OutputFormat
metadata: MetadataPolicy
/**
 * Un rapport de provenance accompagne chaque fichier.
 */
provenance?: boolean
quality: number
}
export interface ExportStartRequest {
collision: CollisionPolicy
planHash: Sha256Hex
planId: PlanId
}
export interface ExportStartResponse {
jobId: JobId
total: number
}
export interface Extension {
author: ShortName
description: BlurbText
disabled: boolean
extensionId: Slug
installedAt: Timestamp
license: ShortName
name: ShortName
sha256: Sha256Hex
styles: number
tables: number
version: number
workflows: number
}
export interface ExtensionDisableRequest {
disabled: boolean
extensionId: Slug
}
export interface ExtensionInspectRequest {
grantId: GrantId
}
export interface ExtensionInstallRequest {
grantId: GrantId
sha256: Sha256Hex
}
export interface ExtensionListResponse {
/**
 * @maxItems 100
 */
items: Extension[]
}
/**
 * `manifest.json`, à la racine de l'archive. Un champ de plus, même « permissions », et le
 * fichier est refusé.
 */
export interface ExtensionManifest {
/**
 * Nom donné par l'utilisateur : ni vide, ni bordé d'espaces.
 */
author: string
compatibleAppVersion: number
description: BlurbText
extensionId: Slug
license: ShortName
name: ShortName
/**
 * @minItems 1
 * @maxItems 100
 */
parts: ExtensionPart[]
schemaVersion: 1
version: number
}
/**
 * Un fichier de l'extension, tel que son manifeste l'annonce.
 */
export interface ExtensionPart {
kind: ExtensionPartKind
path: RelativePath
sha256: Sha256Hex
sizeBytes: number
}
export interface ExtensionRemoveRequest {
extensionId: Slug
}
export interface ExtensionReport {
/**
 * Version déjà installée.
 */
installedVersion?: (number | null)
manifest: ExtensionManifest
/**
 * Empreinte SHA-256, en hexadécimal minuscule.
 */
sha256: string
}
export interface FolderNode {
/**
 * Photos de ce dossier et de ses sous-dossiers.
 */
count: number
folderId: FolderId
name: DisplayText
parentId?: (FolderId | null)
}
/**
 * Accès accordé par l'utilisateur. L'interface ne reçoit jamais le chemin complet.
 */
export interface Grant {
displayName: DisplayText
expiresAt: Timestamp
grantId: GrantId
kind: GrantKind
}
export interface GraphIssue {
edge?: (number | null)
fault: GraphFault
node?: (NodeId | null)
/**
 * Entrée concernée.
 */
port?: (Slug | null)
}
export interface GuardGetRequest {
artifactId: ArtifactId
}
/**
 * Écart avec la même photo sans ses retouches locales, et ce qui passe sans avis.
 */
export interface GuardMeasure {
/**
 * Endroit le plus touché, en parts de la photo cadrée. Absent d'un rapport de
 * provenance : il dirait où est une personne.
 */
at?: (CropRect | null)
key: MessageKey
max: number
min: number
value: number
}
export interface GuardReport {
action: PolicyAction
artifactId: ArtifactId
/**
 * Empreinte SHA-256, en hexadécimal minuscule.
 */
artifactSha256: string
/**
 * Ce qui empêche d'exporter ce résultat aujourd'hui. `null` : il peut l'être.
 */
blockedKey?: (MessageKey | null)
checkedAt: Timestamp
/**
 * Aucune IA n'a touché l'image. Sinon, elle n'a touché que ce qui entoure les personnes
 * (ADR-06 et ADR-12).
 */
classicOnly: boolean
coverage: CoverageState
guardId: GuardId
identityMode: IdentityMode
/**
 * Carte des personnes telle que le détecteur l'a rendue, si elle a servi.
 */
maskSha256?: (Sha256Hex | null)
/**
 * Vide si rien n'était à mesurer.
 * 
 * @maxItems 16
 */
measures: GuardMeasure[]
policyVersion: Slug
/**
 * @maxItems 32
 */
reasonKeys: MessageKey[]
review?: (GuardReview | null)
verdict: GuardVerdict
zone: ProtectedZone
}
/**
 * Avis de l'utilisateur sur ce résultat exact.
 */
export interface GuardReview {
decision: ReviewDecision
reviewedAt: Timestamp
}
/**
 * Accepter demande une confirmation, dans une boîte affichée par le cœur. Un résultat
 * rejeté ne se rattrape pas.
 */
export interface GuardReviewRequest {
/**
 * Empreinte SHA-256, en hexadécimal minuscule.
 */
artifactSha256: string
decision: ReviewDecision
guardId: GuardId
}
export interface GuardReviewResponse {
/**
 * Faux si l'utilisateur n'a pas confirmé : rien n'a changé.
 */
applied: boolean
report: GuardReport
}
export interface HelloParams {
/**
 * Empreinte SHA-256, en hexadécimal minuscule.
 */
buildHash: string
protocolVersion: 1
}
/**
 * Développe la photo à sa taille, sans les personnes : ce que le moteur d'analyse a le droit
 * de voir avant d'agrandir. Entrées : celles d'une recette ; le masque en fait partie si
 * `guarded` ou `development.people` est présent.
 */
export interface HideParams {
development: Development
/**
 * Le masque délimite des personnes à protéger. Faux : l'utilisateur a confirmé qu'il n'y
 * a personne.
 */
guarded: boolean
}
export interface HslBand8 {
hue?: (Degrees | null)
luminance?: (Percent | null)
saturation?: (Percent | null)
}
export interface IccImportRequest {
/**
 * @minItems 1
 * @maxItems 20
 */
grantIds: GrantId[]
}
export interface IccImportResponse {
/**
 * Profils ajoutés par cette demande.
 * 
 * @maxItems 20
 */
items: IccProfile[]
/**
 * @maxItems 20
 */
refused: JobReportItem[]
}
export interface IccProfile {
device: DeviceKind
importedAt: Timestamp
inks: DeviceInks
name: ShortName
profileId: ColorProfileId
}
/**
 * Fichier écarté, et pourquoi.
 */
export interface JobReportItem {
name: DisplayText
reasonKey: MessageKey
}
export interface IccListResponse {
/**
 * @maxItems 500
 */
items: IccProfile[]
}
export interface IccRemoveRequest {
profileId: ColorProfileId
}
/**
 * Seule commande qui change le mode d'une retouche ; `variant.select` rend à une variante
 * celui qu'elle avait, avec la même confirmation. Un mode moins protecteur demande une
 * confirmation, dans une boîte affichée par le cœur.
 */
export interface IdentitySetModeRequest {
assetId: AssetId
expectedRevisionId: RevisionId
mode: IdentityMode
}
export interface IdentitySetModeResponse {
/**
 * Faux si l'utilisateur a refusé : rien n'a changé.
 */
applied: boolean
/**
 * Réglages ramenés aux bornes du nouveau mode.
 * 
 * @maxItems 64
 */
changes: RecipeChange[]
state: RecipeState
}
export interface RecipeState {
check: RecipeCheck
limits: RecipeLimits
/**
 * Lumière notée par l'appareil, en kelvins ; fichiers RAW seulement.
 */
shotKelvin?: (number | null)
snapshot: RecipeSnapshot
}
/**
 * Recette telle qu'elle peut être appliquée. Rien n'est réduit en silence.
 */
export interface RecipeCheck {
adjustments: Adjustments
/**
 * @maxItems 64
 */
changes: RecipeChange[]
crop: CropRect1
/**
 * Un bord du cadre traverse une zone où quelqu'un a été vu.
 */
cutsPeople: boolean
decision: PolicyDecision
frame: PixelSize2
size: PixelSize3
/**
 * D'un point de `frame` vers le même point de la photo, tous deux en fractions :
 * trois lignes de trois nombres, la dernière donnant le diviseur. Les zones sont
 * attachées à la photo, l'écran les dessine sur `frame`.
 * 
 * @minItems 9
 * @maxItems 9
 */
toPhoto: number[]
}
/**
 * Recadrage en fractions de l'image redressée.
 */
export interface CropRect1 {
height: Unit
width: Unit
x: Unit
y: Unit
}
export interface PolicyDecision {
action: PolicyAction
/**
 * @maxItems 32
 */
reasonKeys: MessageKey[]
}
/**
 * Dimensions d'une image, en pixels.
 */
export interface PixelSize2 {
height: number
width: number
}
/**
 * Dimensions d'une image, en pixels.
 */
export interface PixelSize3 {
height: number
width: number
}
export interface RecipeLimits {
coverage: CoverageState
identityMode: IdentityMode
/**
 * Réglages bornés (doc 19). Les autres gardent tout leur domaine.
 * 
 * @maxItems 64
 */
limits: RecipeLimit[]
/**
 * Vrai si l'utilisateur a confirmé qu'il n'y a personne sur la photo.
 */
nobody: boolean
/**
 * Bornes plus serrées qui restent celles des personnes, quand un masque les délimite.
 * 
 * @maxItems 64
 */
people: RecipeLimit[]
zone: ProtectedZone
}
/**
 * Domaine permis à un réglage. Deux zéros : réglage indisponible.
 */
export interface RecipeLimit {
key: MessageKey
max: number
min: number
}
export interface RecipeSnapshot {
adjustments: Adjustments
assetId: AssetId
createdAt: Timestamp
identityMode: IdentityMode
parentRevisionId?: (RevisionId | null)
policyVersion: Slug
recipeHash: Sha256Hex
revisionId: RevisionId
workingSpace: "linear-srgb-unbounded"
}
export interface JobAccepted {
jobId: JobId
}
/**
 * Bilan d'un import ou d'un export.
 */
export interface JobReport {
failed: number
/**
 * Premiers fichiers écartés ; les compteurs restent exacts.
 * 
 * @maxItems 200
 */
items: JobReportItem[]
/**
 * Déjà présents.
 */
skipped: number
succeeded: number
}
export interface JobSummary {
artifact?: (ArtifactRef | null)
assetId?: (AssetId | null)
attempt: number
batchId?: (BatchId | null)
createdAt: Timestamp
errorCode?: (ErrorCode | null)
jobId: JobId
kind: JobKind
report?: (JobReport | null)
state: JobState
updatedAt: Timestamp
/**
 * Croît à chaque changement ; exigée pour annuler ou relancer.
 */
version: number
}
/**
 * Texte seulement. La position et l'historique de retouche n'en font jamais partie.
 */
export interface Legend {
caption?: (NoteText | null)
/**
 * @maxItems 8
 */
creators: DisplayText[]
/**
 * @maxItems 64
 */
keywords: ShortName[]
rights?: (DisplayText | null)
title?: (DisplayText | null)
}
/**
 * Nombre de photos de chaque vue, et de groupes de doublons.
 */
export interface LibraryCounts {
all: number
copies: number
enlarged: number
lastImport: number
missing: number
nobodySeen: number
picked: number
rejected: number
removed: number
series: number
similar: number
toCheck: number
/**
 * Photos pas encore analysées, original présent.
 */
unanalyzed: number
}
export interface LibraryOverview {
/**
 * @maxItems 1000
 */
collections: Collection[]
counts: LibraryCounts
/**
 * @maxItems 5000
 */
folders: FolderNode[]
/**
 * @maxItems 1000
 */
tags: TagCount[]
}
export interface TagCount {
count: number
name: ShortName
tagId: TagId
}
export interface LibraryOverviewRequest {
projectId?: (ProjectId | null)
}
export interface LibrarySettings {
descending: boolean
layout: LibraryLayout
sort: AssetSort
/**
 * Importer un dossier prend aussi ses sous-dossiers.
 */
subfolders: boolean
tileSize: TileSize
}
export interface LibraryUndoRequest {
changeId: ChangeId
}
/**
 * Texte de licence ou d'attribution, à montrer en entier.
 */
export interface LicenseText {
body: LongText
id: Slug
title: DisplayText
}
/**
 * Couleur d'une lumière, en part de son vert (sRGB linéaire).
 */
export interface LightColour {
blue: number
red: number
}
export interface MaskEditParams {
adjustments: Adjustments
}
export interface McpCallRequest {
/**
 * Texte libre, sur plusieurs lignes. Peut être vide.
 */
arguments: string
/**
 * Suit une action de bout en bout.
 */
callId: string
definitionSha256: Sha256Hex
serverId: McpServerId
toolId: string
}
export interface McpCallResponse {
/**
 * Mots du serveur, si la réponse en contient.
 */
comment?: (NoteText | null)
/**
 * Faux : l'utilisateur a refusé, rien n'est parti.
 */
sent: boolean
/**
 * Réglages proposés, contrôlés par le contrat. Rien n'est appliqué.
 */
suggestion?: (Adjustments | null)
}
export interface McpCancelRequest {
callId: CorrelationId
}
export interface McpCancelResponse {
cancelled: boolean
}
export interface McpDiscoverResponse {
/**
 * Le serveur en annonce davantage.
 */
more: boolean
/**
 * @maxItems 100
 */
tools: McpTool[]
}
/**
 * Un outil, dans les mots du serveur : textes non fiables, à montrer comme tels.
 */
export interface McpTool {
/**
 * Texte libre, sur plusieurs lignes. Peut être vide.
 */
argumentsSchema: string
/**
 * Empreinte SHA-256, en hexadécimal minuscule.
 */
definitionSha256: string
description: NoteText
/**
 * Pourquoi l'application ne l'appellera pas.
 */
refusedKey?: (MessageKey | null)
title: DisplayText
toolId: string
}
export interface McpListResponse {
/**
 * @maxItems 20
 */
items: McpServer[]
}
export interface McpServer {
/**
 * Texte affiché, sans caractère de contrôle.
 */
address: string
hasToken: boolean
name: ShortName
registeredAt: Timestamp
serverId: McpServerId
}
export interface McpRegisterRequest {
name: ShortName
transport: McpTransport
/**
 * Demander un jeton dans la boîte de Windows.
 */
withToken: boolean
}
export interface McpRegisterResponse {
/**
 * `null` : l'utilisateur a refusé.
 */
server?: (McpServer | null)
}
export interface McpServerRequest {
serverId: McpServerId
}
/**
 * Catalogue signé par l'éditeur de l'application.
 */
export interface ModelCatalog {
issuedAt: Timestamp
/**
 * @maxItems 200
 */
models: CatalogModel[]
schemaVersion: 1
/**
 * Augmente à chaque publication : un catalogue plus ancien est refusé.
 */
sequence: number
/**
 * @maxItems 100
 */
texts: LicenseText[]
}
export interface ModelCatalogResponse {
/**
 * Faux : le catalogue manque ou a été refusé, et `reasonKey` dit pourquoi.
 */
available: boolean
issuedAt?: (Timestamp | null)
/**
 * @maxItems 200
 */
items: ModelView[]
reasonKey?: (MessageKey | null)
sequence?: (number | null)
}
export interface ModelView {
/**
 * Version dont les travaux se servent.
 */
active: boolean
/**
 * @maxItems 16
 */
credits: DisplayText[]
/**
 * Un travail s'en sert en ce moment.
 */
inUse: boolean
installedAt?: (Timestamp | null)
kind: ModelKind
licenseLabel: LicenseLabel
/**
 * `null` pour un fichier importé : l'application ne connaît pas ses droits.
 */
licenses?: (ModelLicenses | null)
model: ModelRef
name: LocalText
/**
 * C ou D (doc 19) ; `null` pour une analyse. Un fichier importé est toujours D.
 */
operationClass?: (OperationClass | null)
publisher: DisplayText
reasonKey?: (MessageKey | null)
/**
 * @maxItems 8
 */
scales: number[]
sizeBytes: number
source: ModelSource
state: ModelState
summary: LocalText
task?: (ModelTask | null)
}
export interface ModelTask {
bytesDone: number
bytesTotal: number
/**
 * Pourquoi il s'est arrêté.
 */
errorKey?: (MessageKey | null)
model: ModelRef
state: ModelState
taskId: ModelTaskId
updatedAt: Timestamp
}
export interface ModelImportRequest {
grantId: GrantId
}
export interface ModelInstallRequest {
model: ModelRef
planHash: Sha256Hex
}
/**
 * `accepted` est faux si l'utilisateur a refusé dans la boîte de Windows.
 */
export interface ModelInstallResponse {
accepted: boolean
task?: (ModelTask | null)
}
export interface ModelInstalledResponse {
/**
 * Place prise sur le disque.
 */
bytes: number
/**
 * @maxItems 500
 */
items: ModelView[]
}
/**
 * Tout ce qu'il faut lire avant d'installer. Rien n'est encore demandé à Internet.
 */
export interface ModelPlan {
/**
 * Ce qui empêche l'installation.
 * 
 * @maxItems 16
 */
blockers: MessageKey[]
downloadBytes: number
freeBytes: number
/**
 * Texte affiché, sans caractère de contrôle.
 */
host: string
model: ModelView
planHash: Sha256Hex
/**
 * Place à garder libre pendant l'installation.
 */
requiredBytes: number
/**
 * @maxItems 8
 */
texts: LicenseText[]
}
export interface ModelSelfTestResponse {
/**
 * Durée d'un passage sur un petit carré, au processeur.
 */
elapsedUs: number
model: ModelView
passed: boolean
reasonKey?: (MessageKey | null)
}
export interface ModelTaskRequest {
taskId: ModelTaskId
}
/**
 * Une connexion faite par l'application : jamais son contenu.
 */
export interface NetworkUse {
at: Timestamp
elapsedMs: number
host: DisplayText
purpose: NetworkPurpose
receivedBytes: number
sentBytes: number
/**
 * Réponse du site ; `null` : aucune.
 */
status?: (number | null)
}
export interface ProtectParams {
policy: "inherit"
}
export interface RemoveParams {
ifUnavailable: IfUnavailable
}
export interface ResampleNodeParams {
dimension: DimensionSpec
mode: ResampleMode
upscaleOnly: boolean
}
export interface RestoreParams {
ifUnavailable: IfUnavailable
strength: Unit
}
/**
 * Lit toute l'image, en fait une vignette JPEG redressée et mesure la photo.
 */
export interface ThumbnailParams {
longEdge: number
maxPixels: number
}
/**
 * Lit toute l'image et l'écrit redressée au format de travail, réduite si elle dépasse
 * `longEdge` : de quoi y chercher des personnes.
 */
export interface ReduceParams {
longEdge: number
maxPixels: number
}
/**
 * Développe la photo, puis l'amène à la taille demandée.
 */
export interface ResampleParams {
development: Development
kernel: ResampleKernel
target: PixelSize4
}
/**
 * Dimensions d'une image, en pixels.
 */
export interface PixelSize4 {
height: number
width: number
}
export interface PreviewParams {
development: Development
generation: number
/**
 * Épreuve de sortie. Pour un profil importé, son fichier est la dernière entrée.
 */
proof?: (Proof | null)
/**
 * Montre toute la photo tournée ; le vide est transparent.
 */
uncropped: boolean
viewport: Viewport
}
/**
 * Montre la photo comme la rendrait un autre espace de couleur. Une estimation : l'écran
 * n'est pas étalonné, ni le papier ni l'encre ne sont imités.
 */
export interface Proof {
/**
 * Peint en magenta les couleurs perdues.
 */
alert: boolean
color: OutputColor
/**
 * Sans effet pour les quatre espaces de l'application, qui coupent ce qui dépasse.
 */
intent: ("relative" | "perceptual")
}
/**
 * Partie visible, en pixels de l'image montrée.
 */
export interface Viewport {
output: PixelSize5
size: PixelSize
x: number
y: number
}
/**
 * Dimensions d'une image, en pixels.
 */
export interface PixelSize5 {
height: number
width: number
}
/**
 * Lit la couleur de la photo autour d'un point, avant tout réglage de couleur.
 */
export interface SampleParams {
adjustments: Adjustments1
point: PointedAt
}
/**
 * Réglages non destructifs. Un champ absent est neutre.
 */
export interface Adjustments1 {
auto_exposure_max_ev?: (AutoExposureEv | null)
blacks?: (Percent | null)
chromatic_aberration?: (boolean | null)
contrast?: (Percent | null)
crop?: (CropRect | null)
curve_blue?: (Curve | null)
curve_green?: (Curve | null)
curve_luma?: (Curve | null)
curve_red?: (Curve | null)
deblock?: (Unit | null)
deblur?: (Unit | null)
dehaze?: (Unit | null)
denoise_chroma?: (Unit | null)
denoise_luma?: (Unit | null)
exposure_ev?: (ExposureEv | null)
flip_horizontal?: (boolean | null)
grain?: (Grain | null)
highlights?: (Percent | null)
hot_pixels?: (boolean | null)
hsl?: (Hsl | null)
local_contrast?: (Percent | null)
lut?: (LutUse | null)
masks?: (Masks | null)
/**
 * Efface les vagues de couleur d'un tissu ou d'un écran photographiés.
 */
moire?: (Unit | null)
monochrome?: (Monochrome | null)
perspective?: (Perspective | null)
repairs?: (Repairs | null)
rotation_deg?: (Degrees | null)
saturation?: (Percent | null)
shadows?: (Percent | null)
sharpen_amount?: (Unit | null)
sharpen_radius_px?: (RadiusPx | null)
sharpen_threshold?: (Unit | null)
split_tone?: (SplitTone | null)
/**
 * RAW seulement.
 */
temperature_kelvin?: (Kelvin | null)
/**
 * Images déjà développées : décalage relatif, neutre à 0.
 */
temperature_shift?: (Percent | null)
tint?: (Percent | null)
vibrance?: (Percent | null)
vignette?: (Unit | null)
whites?: (Percent | null)
}
/**
 * Endroit de l'image montrée que l'utilisateur désigne.
 */
export interface PointedAt {
/**
 * Rayon regardé, en fraction du grand côté.
 */
radius: number
/**
 * L'image montrée est toute la photo tournée, sans recadrage.
 */
uncropped: boolean
/**
 * Fraction entre 0 et 1.
 */
x: number
y: Unit
}
/**
 * Mesures d'une photo entière, faites par calcul. Aucune personne n'est cherchée.
 */
export interface PhotoMetrics {
/**
 * Fraction entre 0 et 1.
 */
black: number
/**
 * Fraction entre 0 et 1.
 */
brightness: number
/**
 * Couleur moyenne de 16 zones.
 */
colours: string
/**
 * Empreinte visuelle : deux photos semblables ont presque les mêmes bits.
 */
fingerprint: string
high: Unit
/**
 * Couleur de la lumière ; `null` si deux façons de l'estimer se contredisent.
 */
light?: (LightColour | null)
/**
 * Fraction entre 0 et 1.
 */
low: number
/**
 * Bruit des zones unies, à la taille de l'écran ; `null` s'il n'y en a pas.
 */
noise?: (Unit | null)
/**
 * Netteté de la zone la plus nette, de 0 à 1 ; `null` si l'image n'a aucun détail.
 */
sharpness?: (Unit | null)
/**
 * Méthode de mesure. Un autre numéro : la photo se mesure de nouveau.
 */
version: number
/**
 * Fraction entre 0 et 1.
 */
white: number
}
export interface PickerOpenRequest {
multiple: boolean
purpose: PickerPurpose
}
/**
 * Liste vide si l'utilisateur annule.
 */
export interface PickerOpenResponse {
/**
 * @maxItems 10000
 */
grants: Grant[]
}
/**
 * Preset : des réglages, jamais du code, une adresse ou un mode de protection.
 */
export interface Preset {
author: DisplayText
compatibleAppVersion: number
createdAt: Timestamp
description: BlurbText
id: Slug
/**
 * @maxItems 64
 */
intensityInterpolatableKeys: Slug[]
intent: Slug
license: DisplayText
name: DisplayText
parameters: Adjustments
policy: "inherit"
/**
 * @maxItems 32
 */
requiredCapabilities: Slug[]
schemaVersion: 1
version: number
}
/**
 * Essaie un style sur une photo, sans rien enregistrer.
 */
export interface PresetApplyRequest {
adjustments: Adjustments2
assetId: AssetId
intensity: Unit
presetId: Slug
}
/**
 * Réglages non destructifs. Un champ absent est neutre.
 */
export interface Adjustments2 {
auto_exposure_max_ev?: (AutoExposureEv | null)
blacks?: (Percent | null)
chromatic_aberration?: (boolean | null)
contrast?: (Percent | null)
crop?: (CropRect | null)
curve_blue?: (Curve | null)
curve_green?: (Curve | null)
curve_luma?: (Curve | null)
curve_red?: (Curve | null)
deblock?: (Unit | null)
deblur?: (Unit | null)
dehaze?: (Unit | null)
denoise_chroma?: (Unit | null)
denoise_luma?: (Unit | null)
exposure_ev?: (ExposureEv | null)
flip_horizontal?: (boolean | null)
grain?: (Grain | null)
highlights?: (Percent | null)
hot_pixels?: (boolean | null)
hsl?: (Hsl | null)
local_contrast?: (Percent | null)
lut?: (LutUse | null)
masks?: (Masks | null)
/**
 * Efface les vagues de couleur d'un tissu ou d'un écran photographiés.
 */
moire?: (Unit | null)
monochrome?: (Monochrome | null)
perspective?: (Perspective | null)
repairs?: (Repairs | null)
rotation_deg?: (Degrees | null)
saturation?: (Percent | null)
shadows?: (Percent | null)
sharpen_amount?: (Unit | null)
sharpen_radius_px?: (RadiusPx | null)
sharpen_threshold?: (Unit | null)
split_tone?: (SplitTone | null)
/**
 * RAW seulement.
 */
temperature_kelvin?: (Kelvin | null)
/**
 * Images déjà développées : décalage relatif, neutre à 0.
 */
temperature_shift?: (Percent | null)
tint?: (Percent | null)
vibrance?: (Percent | null)
vignette?: (Unit | null)
whites?: (Percent | null)
}
export interface PresetApplyResponse {
check: RecipeCheck
/**
 * Réglages du style qui ne vont pas à cette photo, laissés de côté.
 * 
 * @maxItems 64
 */
skipped: MessageKey[]
}
export interface PresetDeleteRequest {
presetId: Slug
}
export interface PresetExportRequest {
folderGrantId: GrantId
presetId: Slug
}
export interface PresetExportResponse {
fileName: DisplayText
/**
 * Le style se servait d'une table de couleurs importée : elle ne voyage pas avec lui.
 */
withoutTable: boolean
}
export interface PresetFavoriteRequest {
favorite: boolean
presetId: Slug
}
export interface PresetImportRequest {
/**
 * @minItems 1
 * @maxItems 100
 */
grantIds: GrantId[]
}
export interface PresetImportResponse {
/**
 * @maxItems 100
 */
items: PresetItem[]
/**
 * @maxItems 100
 */
refused: JobReportItem[]
}
export interface PresetItem {
favorite: boolean
origin: PresetOrigin
preset: Preset
}
export interface PresetListResponse {
/**
 * @maxItems 1000
 */
items: PresetItem[]
}
/**
 * Garde la retouche d'une photo comme style. Ni le cadre ni les zones n'en font partie.
 */
export interface PresetSaveRequest {
adjustments: Adjustments
description: BlurbText
name: ShortName
/**
 * Style personnel à remplacer. `null` : en créer un.
 */
presetId?: (Slug | null)
}
export interface PreviewAccepted {
generation: number
previewId: PreviewId
}
export interface PreviewCancelRequest {
previewId: PreviewId
}
export interface PreviewRequest {
artifactId?: (ArtifactId | null)
assetId: AssetId
/**
 * Recette pas encore enregistrée.
 */
draft?: (Adjustments | null)
/**
 * Croît à chaque demande : un résultat plus ancien est ignoré.
 */
generation: number
/**
 * Zone du brouillon à montrer en couleur vive, par son rang.
 */
mark?: (number | null)
/**
 * Volet qui demande : sa nouvelle demande remplace la précédente.
 */
pane: number
/**
 * Montre la photo comme la rendrait un autre espace de couleur.
 */
proof?: (Proof | null)
/**
 * Une seule source : révision, résultat ou brouillon. Aucune : image d'origine.
 */
revisionId?: (RevisionId | null)
/**
 * Montre toute la photo tournée, sans la recadrer ; le vide est transparent.
 */
uncropped: boolean
/**
 * Garde le cadrage, sans aucune retouche : la photo « avant ».
 */
untouched: boolean
viewport: Viewport
}
/**
 * Informations lues dans un fichier, avant tout décodage complet.
 */
export interface ProbeInfo {
bitDepth: BitDepth
/**
 * Marque et modèle de l'appareil.
 */
camera?: (DisplayText | null)
exifOrientation: number
hasAlpha: boolean
hasGps: boolean
iccName?: (DisplayText | null)
/**
 * Titre, texte, auteur, droits et mots-clés écrits dans le fichier.
 */
legend?: (Legend | null)
mediaType: MediaType
/**
 * Lumière notée par l'appareil ; RAW seulement.
 */
shotKelvin?: (number | null)
size: PixelSize6
takenAt?: (PhotoDate | null)
}
/**
 * Dimensions d'une image, en pixels.
 */
export interface PixelSize6 {
height: number
width: number
}
/**
 * Table de couleurs importée (`.cube`).
 */
export interface Profile {
importedAt: Timestamp
name: ShortName
profileId: ColorProfileId
/**
 * Écart moyen sur des teintes de peau de référence, en ΔE (OKLab × 100).
 */
skinShift: number
}
export interface ProfileImportRequest {
/**
 * @minItems 1
 * @maxItems 100
 */
grantIds: GrantId[]
}
export interface ProfileImportResponse {
/**
 * @maxItems 100
 */
items: Profile[]
/**
 * @maxItems 100
 */
refused: JobReportItem[]
}
export interface ProfileListResponse {
/**
 * @maxItems 500
 */
items: Profile[]
}
export interface ProfileRemoveRequest {
profileId: ColorProfileId
}
export interface Project {
archived: boolean
createdAt: Timestamp
name: ShortName
note: NoteText
photoCount: number
projectId: ProjectId
updatedAt: Timestamp
/**
 * Croît à chaque changement ; exigée pour modifier.
 */
version: number
}
/**
 * Un projet archivé disparaît des listes. Ses photos restent.
 */
export interface ProjectArchiveRequest {
archived: boolean
expectedVersion: number
projectId: ProjectId
}
export interface ProjectCount {
count: number
projectId: ProjectId
}
export interface ProjectCreateRequest {
name: ShortName
note: NoteText
}
export interface ProjectListRequest {
archived: boolean
}
export interface ProjectListResponse {
/**
 * @maxItems 1000
 */
items: Project[]
}
export interface ProjectUpdateRequest {
expectedVersion: number
name: ShortName
note: NoteText
projectId: ProjectId
}
/**
 * Programme qui a calculé l'image. Le contrôle a ensuite refait tout le calcul.
 */
export interface ProvenanceEngine {
name: Slug
sha256: Sha256Hex
version: DisplayText
}
/**
 * Fichier exporté, relu et comparé au résultat.
 */
export interface ProvenanceFile {
bitDepth: BitDepth
color: OutputColor
format: OutputFormat
/**
 * Bords coupés ou marges ajoutées pour tenir dans un format exact ; `null` : aucun.
 */
frame?: (Fit | null)
/**
 * JPEG seulement.
 */
quality?: (number | null)
sha256: Sha256Hex
size: PixelSize7
verdict: GuardVerdict
/**
 * Vrai si un filigrane a été posé, jamais sur une personne protégée.
 */
watermark: boolean
}
/**
 * Dimensions d'une image, en pixels.
 */
export interface PixelSize7 {
height: number
width: number
}
/**
 * Un résultat, ou un fichier déjà exporté : un seul des deux.
 */
export interface ProvenanceGetRequest {
artifactId?: (ArtifactId | null)
exportId?: (ExportId | null)
}
export interface ProvenanceGuard {
action: PolicyAction
checkedAt: Timestamp
coverage: CoverageState
identityMode: IdentityMode
/**
 * @maxItems 16
 */
measures: GuardMeasure[]
policyVersion: Slug
/**
 * @maxItems 32
 */
reasonKeys: MessageKey[]
review?: (GuardReview | null)
verdict: GuardVerdict
zone: ProtectedZone
}
/**
 * Modèle appris qui a ajouté du détail loin des personnes, et comment il a été dosé.
 */
export interface ProvenanceLearnt {
/**
 * Fraction entre 0 et 1.
 */
alpha: number
/**
 * Puce de cet ordinateur qui a calculé toute l'image ; `null` : service externe.
 */
chip?: (Chip | null)
/**
 * Pourquoi le processeur a remplacé la puce graphique.
 */
chipFallback?: (MessageKey | null)
/**
 * Classe d'une opération (doc 19).
 */
class: ("A" | "B" | "C" | "D" | "E")
/**
 * Écart type du grain ajouté au décor, en valeurs perçues.
 */
grain: number
model: Slug
name: DisplayText
/**
 * Facteur propre du modèle ; la méthode classique amène ensuite à la taille voulue.
 */
scale: number
/**
 * Netteté du décor juste autour des personnes, rapportée à la méthode classique ;
 * `null` : personne, ou trop peu de décor pour la mesurer.
 */
seam?: (number | null)
/**
 * Service externe qui a reçu une copie de l'image, sans ses informations.
 */
service?: (ProvenanceService | null)
/**
 * `null` : modèle d'un service externe, qui ne donne pas son empreinte.
 */
sha256?: (Sha256Hex | null)
/**
 * Fraction entre 0 et 1.
 */
strength: number
version: DisplayText
}
export interface ProvenanceService {
endpoint: DisplayText
name: DisplayText
sentAt: Timestamp
}
export interface ProvenanceOperation {
/**
 * Classe du doc 19 ; `null` pour le cadrage, commun à toute l'image.
 */
class?: (OperationClass | null)
curve?: (Curve | null)
/**
 * Clé d'un texte traduit par l'interface.
 */
key: string
/**
 * Valeur appliquée sur les personnes délimitées, quand elle est plus douce.
 */
onPeople?: (number | null)
/**
 * Table de couleurs utilisée.
 */
tableSha256?: (Sha256Hex | null)
/**
 * `null` : réglage mis en marche, ou décrit par sa courbe.
 */
value?: (number | null)
/**
 * Rang d'une zone dessinée à la main ; `null` : toute la photo.
 */
zone?: (number | null)
}
export interface ProvenanceReport {
application: DisplayText
/**
 * Un modèle appris était demandé, et la méthode classique l'a remplacé : pourquoi.
 */
classicBecause?: (MessageKey | null)
/**
 * Date et heure UTC.
 */
createdAt: string
/**
 * `null` : résultat fait avant la 0.4, qui ne le notait pas.
 */
engine?: (ProvenanceEngine | null)
file?: (ProvenanceFile | null)
finalSize: PixelSize
format: "teraphoto-provenance"
guard: ProvenanceGuard
/**
 * Vrai si une IA a pu inventer un détail.
 */
inventedDetails: boolean
/**
 * `null` : aucun modèle appris n'a touché l'image.
 */
learnt?: (ProvenanceLearnt | null)
/**
 * Lecture du RAW, puis réglages dans l'ordre alphabétique, puis changement de taille.
 * 
 * @maxItems 512
 */
operations: ProvenanceOperation[]
originalSize: PixelSize8
schemaVersion: 1
statement: ProvenanceStatement
}
/**
 * Dimensions d'une image, en pixels.
 */
export interface PixelSize8 {
height: number
width: number
}
/**
 * La même phrase, pour qui lit le fichier sans l'application.
 */
export interface ProvenanceStatement {
en: DisplayText
fr: DisplayText
}
export interface Provider {
/**
 * Dernier essai réussi de la clé.
 */
checkedAt?: (Timestamp | null)
documentation: HttpsUrl
/**
 * Texte affiché, sans caractère de contrôle.
 */
endpoint: string
/**
 * Une clé est gardée par Windows. Sa valeur ne se relit jamais ici.
 */
hasKey: boolean
/**
 * Sites contactés, et aucun autre.
 * 
 * @maxItems 8
 */
hosts: DisplayText[]
name: DisplayText
price?: (ProviderPrice | null)
providerId: Slug
/**
 * Vrai seulement après un premier résultat reçu et accepté sur cet ordinateur.
 */
qualified: boolean
}
export interface ProviderPrice {
readAt: Timestamp
/**
 * Adresse HTTPS.
 */
source: string
unit: PriceUnit
unitMicros: number
/**
 * Texte affiché, sans caractère de contrôle.
 */
unitName: string
}
export interface ProviderConfigureRequest {
change: ProviderChange
}
export interface ProviderConfigureResponse {
/**
 * Faux : l'utilisateur a refusé dans la boîte de Windows.
 */
applied: boolean
services: ProviderListResponse
}
export interface ProviderListResponse {
/**
 * @maxItems 16
 */
items: Provider[]
/**
 * « Local uniquement » : aucun service externe ne peut être joint.
 */
localOnly: boolean
/**
 * Dépensé, réservé ou incertain ce mois-ci.
 */
monthUsedMicros: number
monthlyBudgetMicros: number
}
/**
 * Une photo à la fois : il n'existe pas d'envoi par lot.
 */
export interface ProviderEstimateRequest {
assetId: AssetId
dimension: DimensionSpec
providerId: Slug
strength: Unit
}
export interface ProviderEstimateResponse {
/**
 * `null` : coût inconnu. Tout le budget restant est alors réservé.
 */
estimateMicros?: (number | null)
expiresAt: Timestamp
leftMicros: number
/**
 * Somme réservée, jamais dépassée dans nos comptes.
 */
maxMicros: number
outputSize: PixelSize
planHash: Sha256Hex
planId: PlanId
price?: (ProviderPrice | null)
sentSize: PixelSize9
}
/**
 * Dimensions d'une image, en pixels.
 */
export interface PixelSize9 {
height: number
width: number
}
export interface ProviderLogResponse {
/**
 * @maxItems 200
 */
items: NetworkUse[]
}
export interface ProviderReconcileRequest {
action: ReconcileAction
taskId: RemoteTaskId
}
export interface ProviderRevokeRequest {
providerId: Slug
}
export interface ProviderSubmitRequest {
consentId: ConsentId
planHash: Sha256Hex
planId: PlanId
}
export interface ProviderSubmitResponse {
jobId: JobId
taskId: RemoteTaskId
}
export interface ProviderTasksRequest {
/**
 * `null` : tous les envois.
 */
assetId?: (AssetId | null)
}
export interface ProviderTasksResponse {
/**
 * @maxItems 200
 */
items: RemoteTask[]
}
export interface RemoteTask {
artifact?: (ArtifactRef | null)
assetId: AssetId
cost: CostState
costMicros: number
createdAt: Timestamp
endpoint: DisplayText
jobId: JobId
providerId: Slug
/**
 * Pourquoi il s'est arrêté.
 */
reasonKey?: (MessageKey | null)
sentAt?: (Timestamp | null)
state: RemoteState
taskId: RemoteTaskId
}
export interface ProviderTestRequest {
providerId: Slug
}
export interface QueueChangeRequest {
expectedVersion: number
jobId: JobId
}
export interface QueueGetRequest {
jobId: JobId
}
export interface QueueListRequest {
assetId?: (AssetId | null)
batchId?: (BatchId | null)
cursor?: (Cursor | null)
limit: number
/**
 * Vide : tous les états.
 * 
 * @maxItems 16
 */
states: JobState[]
}
export interface QueueListResponse {
/**
 * @maxItems 200
 */
items: JobSummary[]
nextCursor?: (Cursor | null)
}
export interface QueuePriorityRequest {
first: boolean
scope: QueueScope
}
export interface QueueScopeRequest {
scope: QueueScope
}
export interface QueueScopeResponse {
changed: number
}
/**
 * Le mode de protection n'est pas un paramètre : il est hérité, et ne change
 * que par `identity.setMode`.
 */
export interface RecipeCommitRequest {
adjustments: Adjustments
assetId: AssetId
/**
 * Révision modifiée ; `null` pour la première.
 */
expectedRevisionId?: (RevisionId | null)
}
/**
 * Réglage modifié par une étape. `null` : neutre, ou valeur qui n'est pas un nombre.
 */
export interface RecipeEdit {
after?: (number | null)
before?: (number | null)
key: MessageKey
}
export interface RecipeGetRequest {
assetId: AssetId
}
export interface RecipeHistoryRequest {
assetId: AssetId
cursor?: (Cursor | null)
limit: number
/**
 * Seulement les étapes qui ont un nom.
 */
named?: boolean
}
export interface RecipeHistoryResponse {
/**
 * @maxItems 100
 */
items: RecipeStep[]
nextCursor?: (Cursor | null)
}
export interface RecipeStep {
createdAt: Timestamp
current: boolean
/**
 * Nombre exact de réglages modifiés.
 */
editCount: number
/**
 * @maxItems 12
 */
edits: RecipeEdit[]
identityMode: IdentityMode
kind: RecipeStepKind
/**
 * Donné par l'utilisateur, avec `recipe.label`.
 */
name?: (ShortName | null)
revisionId: RevisionId
}
/**
 * Donne un nom à une étape de l'historique ; `null` le retire.
 */
export interface RecipeLabelRequest {
assetId: AssetId
name?: (ShortName | null)
revisionId: RevisionId
}
/**
 * Règle la balance des blancs pour que cet endroit devienne gris.
 */
export interface RecipePickWhiteRequest {
adjustments: Adjustments
assetId: AssetId
point: PointedAt
}
export interface RecipePickWhiteResponse {
/**
 * Faux si les réglages ne vont pas assez loin pour rendre l'endroit tout à fait gris.
 */
complete: boolean
/**
 * Fichiers RAW : lumière à choisir. Sinon `null`.
 */
temperatureKelvin?: (Kelvin | null)
/**
 * Photos déjà développées : écart de température. Sinon `null`.
 */
temperatureShift?: (Percent | null)
tint: Percent
}
export interface RecipeRestoreRequest {
assetId: AssetId
expectedRevisionId: RevisionId
revisionId: RevisionId
}
/**
 * Reporte la retouche enregistrée d'une photo, ou un style, sur d'autres photos.
 */
export interface RecipeSpreadRequest {
/**
 * @minItems 1
 * @maxItems 10000
 */
assetIds: AssetId[]
source: SpreadSource
}
export interface RecipeSpreadResponse {
/**
 * Pour revenir en arrière. `null` : rien n'a changé.
 */
changeId?: (ChangeId | null)
changed: number
/**
 * Photos dont un réglage au moins a été ramené à sa borne.
 */
limited: number
/**
 * Réglages ramenés à leur borne, sur une photo au moins.
 * 
 * @maxItems 64
 */
reduced: MessageKey[]
/**
 * Photos laissées telles quelles : le mode Documentaire refuse cette retouche.
 */
refused: number
}
export interface RecipeSuggestRequest {
adjustments: Adjustments3
assetId: AssetId
}
/**
 * Réglages non destructifs. Un champ absent est neutre.
 */
export interface Adjustments3 {
auto_exposure_max_ev?: (AutoExposureEv | null)
blacks?: (Percent | null)
chromatic_aberration?: (boolean | null)
contrast?: (Percent | null)
crop?: (CropRect | null)
curve_blue?: (Curve | null)
curve_green?: (Curve | null)
curve_luma?: (Curve | null)
curve_red?: (Curve | null)
deblock?: (Unit | null)
deblur?: (Unit | null)
dehaze?: (Unit | null)
denoise_chroma?: (Unit | null)
denoise_luma?: (Unit | null)
exposure_ev?: (ExposureEv | null)
flip_horizontal?: (boolean | null)
grain?: (Grain | null)
highlights?: (Percent | null)
hot_pixels?: (boolean | null)
hsl?: (Hsl | null)
local_contrast?: (Percent | null)
lut?: (LutUse | null)
masks?: (Masks | null)
/**
 * Efface les vagues de couleur d'un tissu ou d'un écran photographiés.
 */
moire?: (Unit | null)
monochrome?: (Monochrome | null)
perspective?: (Perspective | null)
repairs?: (Repairs | null)
rotation_deg?: (Degrees | null)
saturation?: (Percent | null)
shadows?: (Percent | null)
sharpen_amount?: (Unit | null)
sharpen_radius_px?: (RadiusPx | null)
sharpen_threshold?: (Unit | null)
split_tone?: (SplitTone | null)
/**
 * RAW seulement.
 */
temperature_kelvin?: (Kelvin | null)
/**
 * Images déjà développées : décalage relatif, neutre à 0.
 */
temperature_shift?: (Percent | null)
tint?: (Percent | null)
vibrance?: (Percent | null)
vignette?: (Unit | null)
whites?: (Percent | null)
}
export interface RecipeSuggestResponse {
/**
 * @maxItems 16
 */
items: Suggestion[]
/**
 * Faux tant que la photo n'a pas été mesurée.
 */
measured: boolean
}
export interface Suggestion {
adjustments: Adjustments4
certainty: Certainty
kind: SuggestionKind
}
/**
 * Réglages non destructifs. Un champ absent est neutre.
 */
export interface Adjustments4 {
auto_exposure_max_ev?: (AutoExposureEv | null)
blacks?: (Percent | null)
chromatic_aberration?: (boolean | null)
contrast?: (Percent | null)
crop?: (CropRect | null)
curve_blue?: (Curve | null)
curve_green?: (Curve | null)
curve_luma?: (Curve | null)
curve_red?: (Curve | null)
deblock?: (Unit | null)
deblur?: (Unit | null)
dehaze?: (Unit | null)
denoise_chroma?: (Unit | null)
denoise_luma?: (Unit | null)
exposure_ev?: (ExposureEv | null)
flip_horizontal?: (boolean | null)
grain?: (Grain | null)
highlights?: (Percent | null)
hot_pixels?: (boolean | null)
hsl?: (Hsl | null)
local_contrast?: (Percent | null)
lut?: (LutUse | null)
masks?: (Masks | null)
/**
 * Efface les vagues de couleur d'un tissu ou d'un écran photographiés.
 */
moire?: (Unit | null)
monochrome?: (Monochrome | null)
perspective?: (Perspective | null)
repairs?: (Repairs | null)
rotation_deg?: (Degrees | null)
saturation?: (Percent | null)
shadows?: (Percent | null)
sharpen_amount?: (Unit | null)
sharpen_radius_px?: (RadiusPx | null)
sharpen_threshold?: (Unit | null)
split_tone?: (SplitTone | null)
/**
 * RAW seulement.
 */
temperature_kelvin?: (Kelvin | null)
/**
 * Images déjà développées : décalage relatif, neutre à 0.
 */
temperature_shift?: (Percent | null)
tint?: (Percent | null)
vibrance?: (Percent | null)
vignette?: (Unit | null)
whites?: (Percent | null)
}
export interface RecipeValidateRequest {
adjustments: Adjustments
assetId: AssetId
}
export interface ResourceSettings {
/**
 * Mémoire accordée au moteur photo ; `null` : les trois quarts de celle de l'ordinateur.
 */
engineMemoryBytes?: (number | null)
/**
 * L'IA n'utilise jamais la puce graphique.
 */
processorOnly?: boolean
/**
 * Place des images de travail ; `null` : selon le disque.
 */
storeLimitBytes?: (number | null)
}
export interface RunParams {
budget: Budget
/**
 * Taille attendue du résultat, si elle est connue.
 */
expected?: (PixelSize | null)
/**
 * @minItems 1
 * @maxItems 8
 */
inputs: WorkerInput[]
jobId: JobId
/**
 * `null` pour un aperçu ou une lecture d'informations.
 */
output?: (RelativePath | null)
policy: WorkerPolicy
protocolVersion: 1
step: Operation
}
/**
 * Fichier que le worker a le droit de lire.
 */
export interface WorkerInput {
path: RelativePath
sha256: Sha256Hex
}
export interface WorkerPolicy {
denyGenerative: boolean
mode: IdentityMode
}
/**
 * Ce que les photos choisies ont en commun.
 */
export interface SelectionDetail {
/**
 * @maxItems 1000
 */
collections: CollectionCount[]
count: number
flag?: (AssetFlag | null)
note?: (NoteText | null)
/**
 * @maxItems 1000
 */
projects: ProjectCount[]
/**
 * `null` si les photos ont des étoiles différentes.
 */
rating?: (number | null)
/**
 * @maxItems 1000
 */
tags: TagCount[]
totalBytes: number
}
export interface Settings {
backup: BackupSettings
display: DisplaySettings
export: ExportSettings
library: LibrarySettings
resources: ResourceSettings
/**
 * Faux jusqu'à la fin de l'accueil.
 */
welcomed: boolean
}
/**
 * Remet les valeurs d'origine de ces sections, et d'elles seules.
 */
export interface SettingsResetRequest {
/**
 * @minItems 1
 * @maxItems 5
 */
sections: SettingsSection[]
}
/**
 * Une section est remplacée en entier ; `null` la laisse comme elle est.
 */
export interface SettingsUpdateRequest {
backup?: (BackupSettings | null)
display?: (DisplaySettings | null)
export?: (ExportSettings | null)
library?: (LibrarySettings | null)
resources?: (ResourceSettings | null)
welcomed?: (boolean | null)
}
export interface SheetSpec {
columns: number
landscape: boolean
/**
 * Écrit le nom de chaque photo sous elle.
 */
names: boolean
rows: number
/**
 * Texte affiché, sans caractère de contrôle.
 */
title: string
}
export interface SheetStartRequest {
/**
 * @minItems 1
 * @maxItems 10000
 */
assetIds: AssetId[]
destinationGrantId: GrantId
spec: SheetSpec
}
export interface SheetStartResponse {
jobId: JobId
pages: number
}
export interface SimulatedPhoto {
assetId: AssetId
check: RecipeCheck1
/**
 * Renseigné si la photo ne peut pas passer.
 */
refused?: (MessageKey | null)
size?: (PixelSize | null)
/**
 * @maxItems 100
 */
steps: SimulatedStep[]
}
/**
 * Recette telle qu'elle peut être appliquée. Rien n'est réduit en silence.
 */
export interface RecipeCheck1 {
adjustments: Adjustments
/**
 * @maxItems 64
 */
changes: RecipeChange[]
crop: CropRect1
/**
 * Un bord du cadre traverse une zone où quelqu'un a été vu.
 */
cutsPeople: boolean
decision: PolicyDecision
frame: PixelSize2
size: PixelSize3
/**
 * D'un point de `frame` vers le même point de la photo, tous deux en fractions :
 * trois lignes de trois nombres, la dernière donnant le diviseur. Les zones sont
 * attachées à la photo, l'écran les dessine sur `frame`.
 * 
 * @minItems 9
 * @maxItems 9
 */
toPhoto: number[]
}
export interface SimulatedStep {
/**
 * Mesure lue par une condition ; `null` : inconnue.
 */
metric?: (MetricName | null)
node: NodeId
reason?: (MessageKey | null)
state: StepState
value?: (number | null)
}
export interface StorageInfo {
backupBytes: number
/**
 * Catalogue et vignettes.
 */
catalogBytes: number
/**
 * Place libre sur le disque des images de travail.
 */
freeBytes: number
/**
 * Images de travail : elles se recalculent.
 */
workBytes: number
/**
 * `null` : dossier d'origine, dans le profil Windows.
 */
workFolder?: (DisplayText | null)
/**
 * Le dossier choisi est absent : celui d'origine sert à sa place.
 */
workFolderMissing: boolean
/**
 * Place accordée en ce moment, réglée ou automatique.
 */
workLimitBytes: number
}
/**
 * `null` : dossier d'origine. Le cœur est à rouvrir ensuite.
 */
export interface StorageMoveRequest {
grantId?: (GrantId | null)
}
/**
 * Une version que l'on peut installer.
 */
export interface UpdateOffer {
notes: LocalText
publishedAt: Timestamp
sizeBytes: number
version: AppVersion
}
/**
 * Une annonce signée choisie par l'utilisateur ; `null` : l'adresse de l'éditeur. C'est la
 * seule demande de cette application qui se connecte pour une mise à jour.
 */
export interface UpdaterCheckRequest {
grantId?: (GrantId | null)
}
/**
 * La version trouvée, ou la précédente. Une boîte de Windows demande l'accord.
 */
export interface UpdaterInstallRequest {
version: AppVersion
}
/**
 * `true` : l'installateur est lancé et l'application va se fermer.
 */
export interface UpdaterInstallResponse {
started: boolean
}
export interface UpdaterStatus {
/**
 * Trouvée par la dernière vérification.
 */
found?: (UpdateOffer | null)
/**
 * L'installateur de la version en service est gardé : on pourra y revenir.
 */
kept: boolean
/**
 * Une adresse a été fixée à la construction. Faux : seul un fichier signé peut servir.
 */
online: boolean
/**
 * Version d'avant, dont l'installateur a été gardé.
 */
previous?: (UpdateOffer | null)
/**
 * L'application a de quoi vérifier une mise à jour. Faux : aucune n'est acceptée.
 */
ready: boolean
version: AppVersion
}
/**
 * Une retouche du même original. Elle garde son mode de protection et son historique ;
 * les zones protégées et les confirmations sont celles de la photo.
 */
export interface Variant {
createdAt: Timestamp
identityMode: IdentityMode
/**
 * `null` : la retouche d'origine, que l'écran nomme dans sa langue.
 */
name?: (ShortName | null)
/**
 * Celle que l'on voit, que l'on exporte et que les lots prennent.
 */
open: boolean
variantId: VariantId
}
export interface VariantChangeResponse {
/**
 * Faux si l'utilisateur a refusé : rien n'a changé.
 */
applied: boolean
/**
 * Réglages ramenés aux bornes d'aujourd'hui.
 * 
 * @maxItems 64
 */
changes: RecipeChange[]
state: RecipeState
}
/**
 * Commence une variante avec la retouche courante, et l'ouvre.
 */
export interface VariantCreateRequest {
assetId: AssetId
expectedRevisionId: RevisionId
name: ShortName
}
export interface VariantListRequest {
assetId: AssetId
}
/**
 * Vide : la photo n'a qu'une retouche.
 */
export interface VariantListResponse {
/**
 * @maxItems 100
 */
items: Variant[]
}
/**
 * La variante ouverte ne se supprime pas. Une suppression s'annule par `library.undo`.
 */
export interface VariantRemoveRequest {
assetId: AssetId
variantId: VariantId
}
export interface VariantRenameRequest {
assetId: AssetId
name: ShortName
variantId: VariantId
}
/**
 * Ouvre une variante, dans son mode. Un mode moins protecteur que celui de la retouche
 * que l'on quitte demande la même confirmation que `identity.setMode`.
 */
export interface VariantSelectRequest {
assetId: AssetId
expectedRevisionId: RevisionId
variantId: VariantId
}
export interface Watermark {
spec: WatermarkSpec
thumb: WatermarkThumb
watermarkId: WatermarkId
}
export interface WatermarkSpec {
anchor: WatermarkAnchor
content: WatermarkContent
/**
 * Si une personne est à cet endroit, choisir une autre place. Sinon : ne rien écrire.
 */
elsewhere: boolean
opacity: Unit
/**
 * Fraction entre 0 et 1.
 */
scale: number
}
/**
 * Dessin réduit, tel qu'il sera posé : rouge, vert, bleu, opacité, sur 8 bits.
 */
export interface WatermarkThumb {
height: number
rgba: string
width: number
}
export interface WatermarkImportRequest {
grantId: GrantId
}
export interface WatermarkListResponse {
/**
 * @maxItems 50
 */
items: Watermark[]
}
export interface WatermarkRemoveRequest {
watermarkId: WatermarkId
}
export interface WatermarkSaveRequest {
spec: WatermarkSpec
/**
 * Absent : nouveau filigrane.
 */
watermarkId?: (WatermarkId | null)
}
export interface WorkerError {
/**
 * Plage réservée aux erreurs par JSON-RPC 2.0.
 */
code: number
data: WorkerErrorData
/**
 * Texte affiché, sans caractère de contrôle.
 */
message: string
}
export interface WorkerErrorData {
code: ErrorCode
/**
 * Texte plus précis que celui du code.
 */
reason?: (MessageKey | null)
retryable: boolean
}
export interface WorkerFailure {
error: WorkerError
id: RequestId
jsonrpc: "2.0"
}
export interface WorkerHeartbeat {
requestId?: (RequestId | null)
}
export interface WorkerSuccess {
id: RequestId
jsonrpc: "2.0"
result: WorkerResult
}
export interface WorkerMetrics {
peakRamBytes?: (number | null)
wallUs: number
}
export interface WorkerProgress {
done: number
phase: JobPhase
requestId: RequestId
total: number
}
export interface Workflow {
/**
 * @maxItems 400
 */
edges: Edge[]
/**
 * @minItems 1
 * @maxItems 100
 */
nodes: Node[]
schemaVersion: 1
version: number
workflowId: Slug
}
export interface WorkflowDeleteRequest {
workflowId: Slug
}
export interface WorkflowEntry {
/**
 * Commande rapide, sans sa barre.
 */
command?: (Slug | null)
description: BlurbText
name: DisplayText
/**
 * Livré avec l'application : il se copie, il ne se change pas.
 */
shipped: boolean
workflow: Workflow
}
export interface WorkflowExportRequest {
folderGrantId: GrantId
workflowId: Slug
}
export interface WorkflowExportResponse {
fileName: DisplayText
}
export interface WorkflowImportRequest {
/**
 * @minItems 1
 * @maxItems 100
 */
grantIds: GrantId[]
}
export interface WorkflowImportResponse {
/**
 * @maxItems 100
 */
added: Slug[]
/**
 * @maxItems 100
 */
refused: JobReportItem[]
}
export interface WorkflowListResponse {
/**
 * @maxItems 300
 */
items: WorkflowEntry[]
}
export interface WorkflowSaveRequest {
description: BlurbText
name: ShortName
workflow: Workflow1
}
/**
 * Un identifiant déjà connu crée une version de plus. Les anciennes restent.
 */
export interface Workflow1 {
/**
 * @maxItems 400
 */
edges: Edge[]
/**
 * @minItems 1
 * @maxItems 100
 */
nodes: Node[]
schemaVersion: 1
version: number
workflowId: Slug
}
export interface WorkflowSaveResponse {
version: number
workflowId: Slug
}
/**
 * Dit ce que ferait l'enchaînement sur ces photos. Rien n'est lancé ni envoyé.
 */
export interface WorkflowSimulateRequest {
/**
 * @minItems 1
 * @maxItems 50
 */
assetIds: AssetId[]
workflow: Workflow
}
export interface WorkflowSimulateResponse {
/**
 * Place de travail nécessaire au plus fort.
 */
diskBytes: number
/**
 * D'après les agrandissements déjà mesurés sur cet ordinateur.
 */
durationMs?: (number | null)
/**
 * @maxItems 50
 */
photos: SimulatedPhoto[]
}
/**
 * Contrôle un brouillon. Un graphe fautif est ici une réponse, pas une erreur.
 */
export interface WorkflowValidateRequest {
workflow: Workflow
}
export interface WorkflowValidateResponse {
/**
 * @maxItems 100
 */
issues: GraphIssue[]
/**
 * Ordre d'exécution ; vide si le graphe est refusé.
 * 
 * @maxItems 100
 */
order: NodeId[]
}

export const PROTOCOL_VERSION = 1;

/** Canal Tauri de tous les événements. */
export const EVENT_CHANNEL = "tp:event";

/** Commandes livrées à ce jour. Le nom Tauri remplace le point par `_`. */
export interface Commands {
  "system.capabilities": { request: Empty; response: Capabilities };
  "system.benchmark": { request: BenchmarkRequest; response: BenchmarkResponse };
  "picker.open": { request: PickerOpenRequest; response: PickerOpenResponse };
  "project.create": { request: ProjectCreateRequest; response: Project };
  "project.list": { request: ProjectListRequest; response: ProjectListResponse };
  "project.update": { request: ProjectUpdateRequest; response: Project };
  "project.archive": { request: ProjectArchiveRequest; response: Project };
  "asset.import": { request: AssetImportRequest; response: JobAccepted };
  "asset.list": { request: AssetListRequest; response: AssetListResponse };
  "asset.get": { request: AssetGetRequest; response: AssetDetail };
  "asset.legend": { request: AssetGetRequest; response: Legend };
  "asset.relink": { request: AssetRelinkRequest; response: JobAccepted };
  "asset.remove": { request: AssetIdsRequest; response: ChangeReceipt };
  "asset.restore": { request: AssetIdsRequest; response: ChangeReceipt };
  "asset.purge": { request: AssetIdsRequest; response: ChangeReceipt };
  "asset.reveal": { request: AssetGetRequest; response: Empty };
  "asset.select": { request: AssetSelectRequest; response: AssetSelectResponse };
  "asset.describe": { request: AssetIdsRequest; response: SelectionDetail };
  "asset.annotate": { request: AssetAnnotateRequest; response: ChangeReceipt };
  "asset.collections": { request: AssetCollectionsRequest; response: ChangeReceipt };
  "asset.projects": { request: AssetProjectsRequest; response: ChangeReceipt };
  "asset.tags": { request: AssetTagsRequest; response: ChangeReceipt };
  "asset.analyze": { request: AssetAnalyzeRequest; response: JobAccepted };
  "library.overview": { request: LibraryOverviewRequest; response: LibraryOverview };
  "library.undo": { request: LibraryUndoRequest; response: Empty };
  "collection.create": { request: CollectionCreateRequest; response: Collection };
  "collection.update": { request: CollectionUpdateRequest; response: Collection };
  "collection.remove": { request: CollectionRemoveRequest; response: ChangeReceipt };
  "coverage.get": { request: CoverageGetRequest; response: CoverageGetResponse };
  "coverage.search": { request: CoverageSearchRequest; response: CoverageSearchResponse };
  "coverage.zones": { request: AssetGetRequest; response: CoverageZonesResponse };
  "coverage.confirm": { request: CoverageConfirmRequest; response: CoverageConfirmResponse };
  "duplicates.list": { request: DuplicatesListRequest; response: DuplicatesListResponse };
  "duplicates.dismiss": { request: AssetIdsRequest; response: ChangeReceipt };
  "cohort.list": { request: CohortListRequest; response: CohortListResponse };
  "cohort.split": { request: CohortSplitRequest; response: ChangeReceipt };
  "cohort.merge": { request: CohortMergeRequest; response: ChangeReceipt };
  "cohort.setReference": { request: CohortReferenceRequest; response: ChangeReceipt };
  "recipe.get": { request: RecipeGetRequest; response: RecipeState };
  "recipe.validate": { request: RecipeValidateRequest; response: RecipeCheck };
  "recipe.pickWhite": { request: RecipePickWhiteRequest; response: RecipePickWhiteResponse };
  "recipe.commit": { request: RecipeCommitRequest; response: RecipeState };
  "recipe.history": { request: RecipeHistoryRequest; response: RecipeHistoryResponse };
  "recipe.restore": { request: RecipeRestoreRequest; response: RecipeState };
  "recipe.label": { request: RecipeLabelRequest; response: Empty };
  "variant.list": { request: VariantListRequest; response: VariantListResponse };
  "variant.create": { request: VariantCreateRequest; response: VariantChangeResponse };
  "variant.select": { request: VariantSelectRequest; response: VariantChangeResponse };
  "variant.rename": { request: VariantRenameRequest; response: VariantListResponse };
  "variant.remove": { request: VariantRemoveRequest; response: ChangeReceipt };
  "recipe.suggest": { request: RecipeSuggestRequest; response: RecipeSuggestResponse };
  "recipe.spread": { request: RecipeSpreadRequest; response: RecipeSpreadResponse };
  "identity.setMode": { request: IdentitySetModeRequest; response: IdentitySetModeResponse };
  "preview.request": { request: PreviewRequest; response: PreviewAccepted };
  "preview.cancel": { request: PreviewCancelRequest; response: Empty };
  "compare.resolve": { request: CompareResolveRequest; response: CompareResolveResponse };
  "workflow.validate": { request: WorkflowValidateRequest; response: WorkflowValidateResponse };
  "workflow.simulate": { request: WorkflowSimulateRequest; response: WorkflowSimulateResponse };
  "workflow.save": { request: WorkflowSaveRequest; response: WorkflowSaveResponse };
  "workflow.list": { request: Empty; response: WorkflowListResponse };
  "workflow.delete": { request: WorkflowDeleteRequest; response: Empty };
  "workflow.import": { request: WorkflowImportRequest; response: WorkflowImportResponse };
  "workflow.export": { request: WorkflowExportRequest; response: WorkflowExportResponse };
  "preset.list": { request: Empty; response: PresetListResponse };
  "preset.import": { request: PresetImportRequest; response: PresetImportResponse };
  "preset.export": { request: PresetExportRequest; response: PresetExportResponse };
  "preset.apply": { request: PresetApplyRequest; response: PresetApplyResponse };
  "preset.favorite": { request: PresetFavoriteRequest; response: PresetListResponse };
  "preset.save": { request: PresetSaveRequest; response: PresetListResponse };
  "preset.delete": { request: PresetDeleteRequest; response: PresetListResponse };
  "profile.list": { request: Empty; response: ProfileListResponse };
  "profile.import": { request: ProfileImportRequest; response: ProfileImportResponse };
  "profile.remove": { request: ProfileRemoveRequest; response: ProfileListResponse };
  "icc.list": { request: Empty; response: IccListResponse };
  "icc.import": { request: IccImportRequest; response: IccImportResponse };
  "icc.remove": { request: IccRemoveRequest; response: IccListResponse };
  "batch.plan": { request: BatchPlanRequest; response: BatchPlanResponse };
  "batch.start": { request: BatchStartRequest; response: BatchStartResponse };
  "queue.list": { request: QueueListRequest; response: QueueListResponse };
  "queue.get": { request: QueueGetRequest; response: JobSummary };
  "queue.pause": { request: QueueScopeRequest; response: QueueScopeResponse };
  "queue.resume": { request: QueueScopeRequest; response: QueueScopeResponse };
  "queue.cancel": { request: QueueChangeRequest; response: JobSummary };
  "queue.retry": { request: QueueChangeRequest; response: JobSummary };
  "queue.reprioritize": { request: QueuePriorityRequest; response: QueueScopeResponse };
  "guard.get": { request: GuardGetRequest; response: GuardReport };
  "guard.review": { request: GuardReviewRequest; response: GuardReviewResponse };
  "batch.report": { request: BatchReportRequest; response: BatchReport };
  "batch.saveReport": { request: BatchSaveReportRequest; response: BatchSaveReportResponse };
  "watermark.list": { request: Empty; response: WatermarkListResponse };
  "watermark.save": { request: WatermarkSaveRequest; response: Watermark };
  "watermark.import": { request: WatermarkImportRequest; response: Watermark };
  "watermark.remove": { request: WatermarkRemoveRequest; response: Empty };
  "sheet.start": { request: SheetStartRequest; response: SheetStartResponse };
  "export.plan": { request: ExportPlanRequest; response: ExportPlanResponse };
  "provenance.get": { request: ProvenanceGetRequest; response: ProvenanceReport };
  "export.start": { request: ExportStartRequest; response: ExportStartResponse };
  "export.cancel": { request: ExportCancelRequest; response: ExportSummary };
  "export.list": { request: ExportListRequest; response: ExportListResponse };
  "export.reveal": { request: ExportRevealRequest; response: Empty };
  "model.catalog": { request: Empty; response: ModelCatalogResponse };
  "model.installed": { request: Empty; response: ModelInstalledResponse };
  "model.probe": { request: ModelRef; response: ModelPlan };
  "model.install": { request: ModelInstallRequest; response: ModelInstallResponse };
  "model.import": { request: ModelImportRequest; response: ModelInstallResponse };
  "model.pause": { request: ModelTaskRequest; response: ModelTask };
  "model.resume": { request: ModelTaskRequest; response: ModelTask };
  "model.cancel": { request: ModelTaskRequest; response: ModelTask };
  "model.remove": { request: ModelRef; response: ModelInstalledResponse };
  "model.selfTest": { request: ModelRef; response: ModelSelfTestResponse };
  "provider.list": { request: Empty; response: ProviderListResponse };
  "provider.configure": { request: ProviderConfigureRequest; response: ProviderConfigureResponse };
  "provider.test": { request: ProviderTestRequest; response: ProviderListResponse };
  "provider.estimate": { request: ProviderEstimateRequest; response: ProviderEstimateResponse };
  "provider.revoke": { request: ProviderRevokeRequest; response: ProviderListResponse };
  "provider.submit": { request: ProviderSubmitRequest; response: ProviderSubmitResponse };
  "provider.tasks": { request: ProviderTasksRequest; response: ProviderTasksResponse };
  "provider.reconcile": { request: ProviderReconcileRequest; response: RemoteTask };
  "provider.log": { request: Empty; response: ProviderLogResponse };
  "consent.create": { request: ConsentCreateRequest; response: ConsentCreateResponse };
  "consent.revoke": { request: ConsentRevokeRequest; response: ConsentListResponse };
  "consent.list": { request: Empty; response: ConsentListResponse };
  "cost.list": { request: CostListRequest; response: CostListResponse };
  "extension.list": { request: Empty; response: ExtensionListResponse };
  "extension.inspect": { request: ExtensionInspectRequest; response: ExtensionReport };
  "extension.install": { request: ExtensionInstallRequest; response: ExtensionListResponse };
  "extension.disable": { request: ExtensionDisableRequest; response: ExtensionListResponse };
  "extension.remove": { request: ExtensionRemoveRequest; response: ExtensionListResponse };
  "mcp.list": { request: Empty; response: McpListResponse };
  "mcp.register": { request: McpRegisterRequest; response: McpRegisterResponse };
  "mcp.unregister": { request: McpServerRequest; response: McpListResponse };
  "mcp.discover": { request: McpServerRequest; response: McpDiscoverResponse };
  "mcp.call": { request: McpCallRequest; response: McpCallResponse };
  "mcp.cancel": { request: McpCancelRequest; response: McpCancelResponse };
  "settings.get": { request: Empty; response: Settings };
  "settings.update": { request: SettingsUpdateRequest; response: Settings };
  "settings.reset": { request: SettingsResetRequest; response: Settings };
  "storage.get": { request: Empty; response: StorageInfo };
  "storage.move": { request: StorageMoveRequest; response: Empty };
  "storage.clear": { request: Empty; response: StorageInfo };
  "backup.create": { request: BackupCreateRequest; response: Backup };
  "backup.list": { request: Empty; response: BackupListResponse };
  "backup.reveal": { request: BackupRevealRequest; response: Empty };
  "backup.verify": { request: BackupVerifyRequest; response: BackupVerifyResponse };
  "backup.restore": { request: BackupRestoreRequest; response: BackupRestoreResponse };
  "diagnostics.export": { request: DiagnosticsExportRequest; response: DiagnosticsExportResponse };
  "diagnostics.clear": { request: Empty; response: Empty };
  "updater.status": { request: Empty; response: UpdaterStatus };
  "updater.check": { request: UpdaterCheckRequest; response: UpdaterStatus };
  "updater.install": { request: UpdaterInstallRequest; response: UpdaterInstallResponse };
}

export type CommandName = keyof Commands;

export interface ApiSuccess<T> {
  protocolVersion: 1;
  correlationId: CorrelationId;
  ok: true;
  data: T;
}

export type ApiResult<T> = ApiSuccess<T> | ApiFailure;
