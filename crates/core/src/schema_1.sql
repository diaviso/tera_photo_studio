CREATE TABLE migrations(
  version INTEGER PRIMARY KEY, applied_at INTEGER NOT NULL, checksum TEXT NOT NULL) STRICT;

CREATE TABLE assets(
  seq INTEGER PRIMARY KEY, id TEXT NOT NULL UNIQUE,
  content_sha256 TEXT NOT NULL UNIQUE, size_bytes INTEGER NOT NULL, media_type TEXT NOT NULL,
  width INTEGER NOT NULL CHECK(width > 0), height INTEGER NOT NULL CHECK(height > 0),
  orientation INTEGER NOT NULL CHECK(orientation BETWEEN 1 AND 8),
  bit_depth INTEGER NOT NULL CHECK(bit_depth IN (8, 16)),
  has_alpha INTEGER NOT NULL, has_gps INTEGER NOT NULL, icc_name TEXT,
  current_revision_id TEXT NOT NULL REFERENCES revisions(id) DEFERRABLE INITIALLY DEFERRED,
  imported_at INTEGER NOT NULL) STRICT;

-- Une photo reste où elle est ; le même contenu peut exister à plusieurs endroits.
CREATE TABLE asset_locations(
  seq INTEGER PRIMARY KEY, asset_id TEXT NOT NULL REFERENCES assets(id),
  path TEXT NOT NULL, path_key TEXT NOT NULL UNIQUE, file_name TEXT NOT NULL,
  file_identity TEXT NOT NULL, size_bytes INTEGER NOT NULL, modified_ms INTEGER NOT NULL,
  last_verified INTEGER NOT NULL) STRICT;
CREATE INDEX asset_locations_asset ON asset_locations(asset_id);

CREATE TABLE revisions(
  id TEXT PRIMARY KEY, asset_id TEXT NOT NULL REFERENCES assets(id),
  parent_id TEXT REFERENCES revisions(id), recipe_json TEXT NOT NULL, recipe_hash TEXT NOT NULL,
  policy_mode TEXT NOT NULL, created_at INTEGER NOT NULL) STRICT;

-- Un plan est figé : le lancer deux fois rend le même travail.
CREATE TABLE plans(
  id TEXT PRIMARY KEY, kind TEXT NOT NULL, body TEXT NOT NULL, hash TEXT NOT NULL,
  created_at INTEGER NOT NULL, started_as TEXT) STRICT;

CREATE TABLE batches(
  id TEXT PRIMARY KEY, plan_id TEXT NOT NULL UNIQUE REFERENCES plans(id),
  created_at INTEGER NOT NULL) STRICT;

CREATE TABLE jobs(
  seq INTEGER PRIMARY KEY, id TEXT NOT NULL UNIQUE, kind TEXT NOT NULL,
  batch_id TEXT REFERENCES batches(id), asset_id TEXT REFERENCES assets(id),
  state TEXT NOT NULL, version INTEGER NOT NULL DEFAULT 1, attempt INTEGER NOT NULL DEFAULT 0,
  not_before INTEGER NOT NULL DEFAULT 0, body TEXT NOT NULL, position INTEGER NOT NULL DEFAULT 0,
  report TEXT, error_code TEXT, artifact_id TEXT REFERENCES artifacts(id),
  elapsed_ms INTEGER, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL) STRICT;
CREATE INDEX jobs_state ON jobs(state, kind, seq);
CREATE INDEX jobs_batch ON jobs(batch_id);
CREATE INDEX jobs_asset ON jobs(asset_id);

-- `base` : photo décodée et redressée. `master` : résultat. Les fichiers se recalculent.
CREATE TABLE artifacts(
  id TEXT PRIMARY KEY, asset_id TEXT NOT NULL REFERENCES assets(id),
  revision_id TEXT REFERENCES revisions(id), kind TEXT NOT NULL CHECK(kind IN ('base', 'master')),
  sha256 TEXT NOT NULL, width INTEGER NOT NULL, height INTEGER NOT NULL,
  size_bytes INTEGER NOT NULL, stored INTEGER NOT NULL, last_used INTEGER NOT NULL,
  created_at INTEGER NOT NULL) STRICT;
CREATE UNIQUE INDEX artifacts_base ON artifacts(asset_id) WHERE kind = 'base';

CREATE TABLE exports(
  seq INTEGER PRIMARY KEY, id TEXT NOT NULL UNIQUE, job_id TEXT NOT NULL REFERENCES jobs(id),
  artifact_id TEXT NOT NULL REFERENCES artifacts(id), guard_id TEXT REFERENCES guards(id),
  rendition TEXT NOT NULL, folder TEXT NOT NULL, file_name TEXT NOT NULL,
  width INTEGER NOT NULL, height INTEGER NOT NULL, state TEXT NOT NULL, sha256 TEXT,
  error_code TEXT, created_at INTEGER NOT NULL, published_at INTEGER) STRICT;
CREATE INDEX exports_job ON exports(job_id, state);

CREATE TABLE guards(
  seq INTEGER PRIMARY KEY, id TEXT NOT NULL UNIQUE,
  artifact_id TEXT NOT NULL REFERENCES artifacts(id), export_id TEXT REFERENCES exports(id),
  artifact_hash TEXT NOT NULL, baseline_hash TEXT NOT NULL, policy_version TEXT NOT NULL,
  mode TEXT NOT NULL, coverage TEXT NOT NULL, verdict TEXT NOT NULL, reasons TEXT NOT NULL,
  checked_at INTEGER NOT NULL) STRICT;
CREATE INDEX guards_artifact ON guards(artifact_id);
