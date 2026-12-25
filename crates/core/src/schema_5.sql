-- Modèles installés (ADR-18). Le fichier est `models/<id>/<release>/model.onnx` ; `body` garde
-- tout ce qu'on en montrait à l'installation : nom, droits, crédits, capacités (JSON).
CREATE TABLE models(
  id TEXT NOT NULL, release TEXT NOT NULL,
  source TEXT NOT NULL CHECK(source IN ('catalog', 'import')),
  sha256 TEXT NOT NULL, size_bytes INTEGER NOT NULL, body TEXT NOT NULL,
  state TEXT NOT NULL CHECK(state IN ('ready', 'quarantined')), reason TEXT,
  active INTEGER NOT NULL DEFAULT 0 CHECK(active = 0 OR state = 'ready'),
  installed_at INTEGER NOT NULL, tested_at INTEGER NOT NULL,
  PRIMARY KEY(id, release)) STRICT;
-- Une seule version sert à la fois.
CREATE UNIQUE INDEX models_active ON models(id) WHERE active = 1;

-- Installations commencées. Une ligne disparaît quand le modèle est prêt ou l'installation
-- annulée.
CREATE TABLE install_tasks(
  id TEXT PRIMARY KEY, target_kind TEXT NOT NULL CHECK(target_kind IN ('model')),
  target_id TEXT NOT NULL, release TEXT NOT NULL, state TEXT NOT NULL, body TEXT NOT NULL,
  bytes_done INTEGER NOT NULL DEFAULT 0, bytes_total INTEGER NOT NULL,
  etag TEXT, error_key TEXT, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL,
  UNIQUE(target_kind, target_id, release)) STRICT;

-- Plus récent catalogue signé accepté : un plus ancien est refusé.
CREATE TABLE catalog_seen(
  kind TEXT PRIMARY KEY, sequence INTEGER NOT NULL, sha256 TEXT NOT NULL,
  seen_at INTEGER NOT NULL) STRICT;
