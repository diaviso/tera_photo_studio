-- Services externes. Aucune clé ici : Windows les garde (ADR-21). Les sommes sont des
-- millionièmes de dollar.
CREATE TABLE providers(
  id TEXT PRIMARY KEY, price TEXT, checked_at INTEGER) STRICT;

-- Accord de l'utilisateur, pour un seul plan et une seule fois.
CREATE TABLE consents(
  seq INTEGER PRIMARY KEY, id TEXT NOT NULL UNIQUE, plan_id TEXT NOT NULL,
  plan_hash TEXT NOT NULL, provider TEXT NOT NULL, endpoint TEXT NOT NULL,
  asset_id TEXT NOT NULL, photo_sha256 TEXT NOT NULL, recipe_sha256 TEXT NOT NULL,
  max_micros INTEGER NOT NULL CHECK(max_micros > 0),
  created_at INTEGER NOT NULL, expires_at INTEGER NOT NULL,
  used_at INTEGER, revoked_at INTEGER) STRICT;

-- Un envoi. `sending` est écrit avant le départ : coupé là, il devient `unknown` et ne
-- repart jamais seul. `body` : le plan accepté. `artifact_id` : choisi d'avance.
CREATE TABLE provider_tasks(
  seq INTEGER PRIMARY KEY, id TEXT NOT NULL UNIQUE, job_id TEXT NOT NULL UNIQUE,
  consent_id TEXT NOT NULL UNIQUE REFERENCES consents(id), provider TEXT NOT NULL,
  endpoint TEXT NOT NULL, asset_id TEXT NOT NULL, artifact_id TEXT NOT NULL UNIQUE,
  body TEXT NOT NULL,
  state TEXT NOT NULL CHECK(state IN ('ready', 'sending', 'sent', 'fetched', 'done', 'unknown',
    'failed', 'cancelled')),
  request_id TEXT, reason TEXT, created_at INTEGER NOT NULL, sent_at INTEGER) STRICT;
CREATE INDEX provider_tasks_asset ON provider_tasks(asset_id);
-- Le même envoi du service ne peut servir à deux travaux.
CREATE UNIQUE INDEX provider_tasks_request ON provider_tasks(provider, request_id)
  WHERE request_id IS NOT NULL;

-- Registre des dépenses : une ligne par envoi, écrite dans la même transaction que `sending`.
CREATE TABLE costs(
  seq INTEGER PRIMARY KEY, task_id TEXT NOT NULL UNIQUE REFERENCES provider_tasks(id),
  provider TEXT NOT NULL, month TEXT NOT NULL,
  state TEXT NOT NULL CHECK(state IN ('reserved', 'estimate', 'actual', 'unknown', 'released')),
  estimate_micros INTEGER, reserved_micros INTEGER NOT NULL, actual_micros INTEGER,
  at INTEGER NOT NULL) STRICT;
CREATE INDEX costs_month ON costs(month);

-- Journal des connexions : quand, où, pourquoi, combien d'octets. Jamais le contenu.
CREATE TABLE network_uses(
  seq INTEGER PRIMARY KEY, at INTEGER NOT NULL, host TEXT NOT NULL, purpose TEXT NOT NULL,
  status INTEGER, sent_bytes INTEGER NOT NULL, received_bytes INTEGER NOT NULL,
  elapsed_ms INTEGER NOT NULL) STRICT;

-- Extensions : de quoi elles sont faites, et ce qu'elles ont ajouté.
CREATE TABLE extensions(
  id TEXT PRIMARY KEY, sha256 TEXT NOT NULL, manifest TEXT NOT NULL,
  disabled INTEGER NOT NULL DEFAULT 0, installed_at INTEGER NOT NULL) STRICT;
CREATE TABLE extension_items(
  extension_id TEXT NOT NULL REFERENCES extensions(id),
  kind TEXT NOT NULL CHECK(kind IN ('style', 'workflow', 'table')), item_id TEXT NOT NULL,
  PRIMARY KEY(extension_id, kind, item_id)) STRICT, WITHOUT ROWID;
-- Style d'une extension mise en sommeil : gardé, mais plus proposé.
ALTER TABLE presets ADD COLUMN hidden INTEGER NOT NULL DEFAULT 0;

-- Serveurs d'outils approuvés, et la description de chaque outil telle qu'elle a été lue.
CREATE TABLE mcp_servers(
  id TEXT PRIMARY KEY, name TEXT NOT NULL, url TEXT NOT NULL UNIQUE,
  has_token INTEGER NOT NULL, registered_at INTEGER NOT NULL) STRICT;
CREATE TABLE mcp_tools(
  server_id TEXT NOT NULL REFERENCES mcp_servers(id), name TEXT NOT NULL,
  sha256 TEXT NOT NULL, refused TEXT, PRIMARY KEY(server_id, name)) STRICT, WITHOUT ROWID;

-- Mesures de vitesse faites à la demande sur cet ordinateur.
CREATE TABLE benchmarks(
  seq INTEGER PRIMARY KEY, at INTEGER NOT NULL, body TEXT NOT NULL) STRICT;
