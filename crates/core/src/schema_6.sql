-- Styles personnels : le fichier `.terapreset` complet, tel qu'il s'exporte. Les styles
-- livrés sont dans l'application, pas ici.
CREATE TABLE presets(
  id TEXT PRIMARY KEY, preset_json TEXT NOT NULL,
  created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL) STRICT;
-- Mesures de l'assistant (version 2) : étendue de la lumière, bruit, couleur de la lumière.
ALTER TABLE diagnostics ADD COLUMN low REAL;
ALTER TABLE diagnostics ADD COLUMN high REAL;
ALTER TABLE diagnostics ADD COLUMN noise REAL;
ALTER TABLE diagnostics ADD COLUMN light_red REAL;
ALTER TABLE diagnostics ADD COLUMN light_blue REAL;

-- Styles favoris, livrés ou personnels.
CREATE TABLE preset_favorites(id TEXT PRIMARY KEY) STRICT;

-- Scènes que l'utilisateur a arrangées lui-même. Les autres se calculent à la demande.
CREATE TABLE cohort_members(
  asset_id TEXT PRIMARY KEY REFERENCES assets(id), cohort TEXT NOT NULL,
  leader INTEGER NOT NULL DEFAULT 0) STRICT;
CREATE INDEX cohort_of ON cohort_members(cohort);

-- Enchaînements personnels. Une version écrite ne change plus : un lot peut la citer.
CREATE TABLE workflows(
  id TEXT PRIMARY KEY, name TEXT NOT NULL, description TEXT NOT NULL,
  current_version INTEGER NOT NULL, removed_at INTEGER) STRICT;
CREATE TABLE workflow_versions(
  workflow_id TEXT NOT NULL REFERENCES workflows(id), version INTEGER NOT NULL,
  graph_json TEXT NOT NULL, graph_hash TEXT NOT NULL, created_at INTEGER NOT NULL,
  PRIMARY KEY(workflow_id, version)) STRICT, WITHOUT ROWID;
