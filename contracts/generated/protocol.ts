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
 * Poids d'un canal en noir et blanc.
 */
export type ChannelWeight = number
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
export type ErrorCode = ("INVALID_INPUT" | "NOT_FOUND" | "PERMISSION_DENIED" | "SOURCE_CHANGED" | "FORMAT_UNSUPPORTED" | "MODEL_UNAVAILABLE" | "LICENSE_BLOCKED" | "GPU_OOM" | "OUT_OF_SPACE" | "GUARD_REJECTED" | "REVIEW_REQUIRED" | "CONSENT_REQUIRED" | "BUDGET_EXCEEDED" | "NETWORK" | "RATE_LIMIT" | "REMOTE_UNKNOWN" | "CANCELLED" | "TIMEOUT" | "PROTOCOL_MISMATCH" | "INTERNAL")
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
 * Photo du catalogue.
 */
export type AssetId = string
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
export type AssetStatus = ("available" | "missing" | "changed")
/**
 * Accès accordé par une boîte de choix de Windows.
 */
export type GrantId = string
/**
 * Projet.
 */
export type ProjectId = string
/**
 * Position de lecture d'une liste, opaque pour l'interface.
 */
export type Cursor = string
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
width: number
})
/**
 * Facteur d'agrandissement proposé.
 */
export type ScaleFactor = (2 | 3 | 4 | 8)
export type Fit = ("contain" | "cover" | "pad")
/**
 * Nom technique court : preset, workflow, profil, politique.
 */
export type Slug = string
/**
 * Plan figé, de lot ou d'export.
 */
export type PlanId = string
/**
 * Consentement accordé.
 */
export type ConsentId = string
/**
 * Travail de la file.
 */
export type JobId = string
export type MetricName = ("long_edge_px" | "noise_level" | "sharpness" | "compression_level" | "clipped_highlights" | "clipped_shadows" | "mean_luma" | "iso")
export type CompareOp = ("lt" | "le" | "gt" | "ge")
/**
 * Requête envoyée à un worker.
 */
export type RequestId = string
export type GpuVendor = ("nvidia" | "intel" | "amd" | "other")
export type CatalogScope = ("assets" | "projects")
/**
 * Fichier déjà présent à destination. Un original n'est jamais remplacé.
 */
export type CollisionPolicy = ("rename" | "skip" | "replace")
/**
 * Dosage du détail IA : celui de la politique, ou une valeur qu'elle plafonne.
 */
export type DetailStrength = (PolicyDefault | Unit)
export type PolicyDefault = "policy_default"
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
event: "storage.warning"
payload: StorageWarning
})
export type JobPhase = ("prepare" | "decode" | "process" | "compose" | "check" | "encode" | "publish")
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
 * Verdict d'un contrôle.
 */
export type GuardId = string
/**
 * Modèle de nom : texte et jetons `{stem}`, `{preset}`, `{width}`, `{height}`, `{index}`.
 */
export type NameTemplate = string
export type GrantKind = ("file" | "folder")
export type GuardVerdict = ("PASS" | "REVIEW" | "REJECT")
/**
 * Adresse HTTPS.
 */
export type HttpsUrl = string
export type InputColor = ("srgb" | "linear-srgb")
export type InputRange = ("0..1" | "0..255")
export type JobKind = ("import" | "upscale" | "export")
/**
 * Seul format accepté : aucun fichier capable d'exécuter du code.
 */
export type ModelFormat = "onnx"
/**
 * Classe d'une opération (doc 19).
 */
export type OperationClass = ("A" | "B" | "C" | "D" | "E")
export type TargetOs = "windows-x64"
/**
 * Moteur de calcul (ADR-05).
 */
export type Provider = ("cpu" | "directml" | "openvino" | "tensorrt_rtx")
export type ModelKind = ("super_resolution" | "denoise" | "restoration" | "inpainting" | "face_detection" | "person_detection" | "segmentation")
/**
 * Droit établi par une preuve, ou inconnu.
 */
export type Right = ("yes" | "no" | "unknown")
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
export type NodeId = string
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
operation: "classic.resample"
params: ResampleParams
} | {
operation: "preview.render"
params: PreviewParams
} | {
operation: "image.encode"
params: EncodeParams
})
export type ResampleKernel = ("lanczos3_clamped" | "area")
/**
 * Opérations de `tp-image-worker` livrées en 0.1. Celles de l'IA arrivent en P4 et P5.
 */
export type OperationName = ("image.probe" | "image.decode" | "image.thumbnail" | "classic.resample" | "preview.render" | "image.encode")
export type PickerPurpose = ("import_files" | "import_folder" | "export_folder")
export type PixelFormat = "rgba8-srgb"
/**
 * Chemin relatif au dossier de travail d'un worker, séparé par `/`.
 */
export type RelativePath = string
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
grain?: (Grain | null)
highlights?: (Percent | null)
hot_pixels?: (boolean | null)
hsl?: (Hsl | null)
local_contrast?: (Percent | null)
lut?: (LutUse | null)
monochrome?: (Monochrome | null)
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
export interface Monochrome {
blue: ChannelWeight
green: ChannelWeight
red: ChannelWeight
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
export interface AssetDetail {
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
sha256: Sha256Hex
summary: AssetSummary
}
export interface AssetSummary {
assetId: AssetId
coverage: CoverageState
/**
 * Taille du dernier agrandissement réussi.
 */
enlargedTo?: (PixelSize | null)
fileBytes: number
fileName: DisplayText
importedAt: Timestamp
mediaType: MediaType
size: PixelSize1
status: AssetStatus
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
export interface AssetImportRequest {
/**
 * @minItems 1
 * @maxItems 10000
 */
grantIds: GrantId[]
projectId?: (ProjectId | null)
recursive: boolean
}
export interface AssetListRequest {
cursor?: (Cursor | null)
limit: number
projectId?: (ProjectId | null)
}
export interface AssetListResponse {
/**
 * @maxItems 200
 */
items: AssetSummary[]
nextCursor?: (Cursor | null)
total: number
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
upscaleOnly: boolean
workflow: WorkflowRef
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
export interface ColorParams {
adjustments?: (Adjustments | null)
preset?: (Slug | null)
}
export interface CompareItem {
artifact: ArtifactRef
transform: CompareTransform
}
/**
 * Passage des pixels de l'original redressé à ceux de l'image comparée.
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
export interface CoverageItem {
assetId: AssetId
confirmedAt?: (Timestamp | null)
state: CoverageState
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
 * JPEG et WebP seulement.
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
 * @minItems 1
 * @maxItems 16
 */
renditions: RenditionSpec[]
}
export interface ExportPlanResponse {
/**
 * Premiers fichiers du plan ; `total` donne le nombre exact.
 * 
 * @maxItems 200
 */
items: ExportPlanItem[]
planHash: Sha256Hex
planId: PlanId
total: number
}
/**
 * Montre un fichier exporté dans l'Explorateur de Windows.
 */
export interface ExportRevealRequest {
exportId: ExportId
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
/**
 * Accès accordé par l'utilisateur. L'interface ne reçoit jamais le chemin complet.
 */
export interface Grant {
displayName: DisplayText
expiresAt: Timestamp
grantId: GrantId
kind: GrantKind
}
export interface GuardGetRequest {
artifactId: ArtifactId
}
export interface GuardReport {
artifactId: ArtifactId
checkedAt: Timestamp
/**
 * Aucune IA n'a touché l'image (ADR-12).
 */
classicOnly: boolean
coverage: CoverageState
guardId: GuardId
identityMode: IdentityMode
policyVersion: Slug
/**
 * @maxItems 32
 */
reasonKeys: MessageKey[]
verdict: GuardVerdict
}
export interface HelloParams {
/**
 * Empreinte SHA-256, en hexadécimal minuscule.
 */
buildHash: string
protocolVersion: 1
}
export interface HslBand8 {
hue?: (Degrees | null)
luminance?: (Percent | null)
saturation?: (Percent | null)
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
/**
 * Fichier écarté, et pourquoi.
 */
export interface JobReportItem {
name: DisplayText
reasonKey: MessageKey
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
export interface MaskEditParams {
adjustments: Adjustments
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
providers: Provider[]
runtimePack: string
}
export interface ModelLicenses {
code: DisplayText
commercialUse: Right
redistribution: Right
source: HttpsUrl
weights: DisplayText
}
export interface ModelManifest {
artifact: ModelArtifact
capabilities: ModelCapabilities
compatibility: ModelCompatibility
kind: ModelKind
licenses: ModelLicenses
modelId: Slug
origin: ModelOrigin
release: string
schemaVersion: 1
selfTest: ModelSelfTest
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
 * Lit toute l'image et en fait une vignette JPEG redressée.
 */
export interface ThumbnailParams {
longEdge: number
maxPixels: number
}
export interface ResampleParams {
kernel: ResampleKernel
target: PixelSize2
}
/**
 * Dimensions d'une image, en pixels.
 */
export interface PixelSize2 {
height: number
width: number
}
export interface PreviewParams {
adjustments: Adjustments
generation: number
viewport: Viewport
}
/**
 * Partie visible, en pixels de l'image redressée.
 */
export interface Viewport {
output: PixelSize3
size: PixelSize
x: number
y: number
}
/**
 * Dimensions d'une image, en pixels.
 */
export interface PixelSize3 {
height: number
width: number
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
description: DisplayText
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
export interface PreviewAccepted {
generation: number
previewId: PreviewId
}
export interface PreviewCancelRequest {
previewId: PreviewId
}
export interface PreviewRequest {
/**
 * Résultat à montrer à la place ; exclut révision et brouillon.
 */
artifactId?: (ArtifactId | null)
assetId: AssetId
/**
 * Brouillon non enregistré, appliqué par-dessus.
 */
draft?: (Adjustments | null)
/**
 * Croît à chaque demande : un résultat plus ancien est ignoré.
 */
generation: number
/**
 * `null` : image d'origine.
 */
revisionId?: (RevisionId | null)
viewport: Viewport
}
/**
 * Informations lues dans un fichier, avant tout décodage complet.
 */
export interface ProbeInfo {
bitDepth: BitDepth
exifOrientation: number
hasAlpha: boolean
hasGps: boolean
iccName?: (DisplayText | null)
mediaType: MediaType
size: PixelSize4
}
/**
 * Dimensions d'une image, en pixels.
 */
export interface PixelSize4 {
height: number
width: number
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

export const PROTOCOL_VERSION = 1;

/** Canal Tauri de tous les événements. */
export const EVENT_CHANNEL = "tp:event";

/** Commandes livrées à ce jour. Le nom Tauri remplace le point par `_`. */
export interface Commands {
  "system.capabilities": { request: Empty; response: Capabilities };
  "picker.open": { request: PickerOpenRequest; response: PickerOpenResponse };
  "asset.import": { request: AssetImportRequest; response: JobAccepted };
  "asset.list": { request: AssetListRequest; response: AssetListResponse };
  "asset.get": { request: AssetGetRequest; response: AssetDetail };
  "coverage.get": { request: CoverageGetRequest; response: CoverageGetResponse };
  "recipe.commit": { request: RecipeCommitRequest; response: RecipeSnapshot };
  "preview.request": { request: PreviewRequest; response: PreviewAccepted };
  "preview.cancel": { request: PreviewCancelRequest; response: Empty };
  "compare.resolve": { request: CompareResolveRequest; response: CompareResolveResponse };
  "batch.plan": { request: BatchPlanRequest; response: BatchPlanResponse };
  "batch.start": { request: BatchStartRequest; response: BatchStartResponse };
  "queue.list": { request: QueueListRequest; response: QueueListResponse };
  "queue.get": { request: QueueGetRequest; response: JobSummary };
  "queue.cancel": { request: QueueChangeRequest; response: JobSummary };
  "queue.retry": { request: QueueChangeRequest; response: JobSummary };
  "guard.get": { request: GuardGetRequest; response: GuardReport };
  "export.plan": { request: ExportPlanRequest; response: ExportPlanResponse };
  "export.start": { request: ExportStartRequest; response: ExportStartResponse };
  "export.cancel": { request: ExportCancelRequest; response: ExportSummary };
  "export.list": { request: ExportListRequest; response: ExportListResponse };
  "export.reveal": { request: ExportRevealRequest; response: Empty };
}

export type CommandName = keyof Commands;

export interface ApiSuccess<T> {
  protocolVersion: 1;
  correlationId: CorrelationId;
  ok: true;
  data: T;
}

export type ApiResult<T> = ApiSuccess<T> | ApiFailure;
