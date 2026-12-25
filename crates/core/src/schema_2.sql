-- Dossiers des originaux, avec leurs parents : l'arborescence montrée à l'utilisateur.
CREATE TABLE folders(
  seq INTEGER PRIMARY KEY, id TEXT NOT NULL UNIQUE, parent INTEGER REFERENCES folders(seq),
  path TEXT NOT NULL, path_key TEXT NOT NULL UNIQUE, name TEXT NOT NULL) STRICT;
ALTER TABLE asset_locations ADD COLUMN folder INTEGER REFERENCES folders(seq);
ALTER TABLE asset_locations ADD COLUMN present INTEGER NOT NULL DEFAULT 1;
CREATE INDEX asset_locations_folder ON asset_locations(folder);

ALTER TABLE assets ADD COLUMN rating INTEGER NOT NULL DEFAULT 0 CHECK(rating BETWEEN 0 AND 5);
ALTER TABLE assets ADD COLUMN flag TEXT NOT NULL DEFAULT 'unmarked'
  CHECK(flag IN ('unmarked', 'picked', 'rejected'));
ALTER TABLE assets ADD COLUMN note TEXT NOT NULL DEFAULT '';
ALTER TABLE assets ADD COLUMN camera TEXT;
-- Heure de l'appareil, comptée comme si elle était en temps universel.
ALTER TABLE assets ADD COLUMN taken_ms INTEGER;
-- Travail d'import qui a ajouté la photo.
ALTER TABLE assets ADD COLUMN import_id TEXT;
ALTER TABLE assets ADD COLUMN removed_at INTEGER;
ALTER TABLE assets ADD COLUMN source TEXT NOT NULL DEFAULT 'available'
  CHECK(source IN ('available', 'missing', 'changed'));
-- Tenus à jour par le cœur : nom montré, nom pour trier, mots pour chercher.
ALTER TABLE assets ADD COLUMN name TEXT NOT NULL DEFAULT '?';
ALTER TABLE assets ADD COLUMN name_key TEXT NOT NULL DEFAULT '';
ALTER TABLE assets ADD COLUMN search TEXT NOT NULL DEFAULT '';
CREATE INDEX assets_import ON assets(import_id);

CREATE TABLE projects(
  seq INTEGER PRIMARY KEY, id TEXT NOT NULL UNIQUE, name TEXT NOT NULL, note TEXT NOT NULL,
  version INTEGER NOT NULL DEFAULT 1, archived_at INTEGER,
  created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL) STRICT;
CREATE TABLE project_assets(
  project_id TEXT NOT NULL REFERENCES projects(id), asset_id TEXT NOT NULL REFERENCES assets(id),
  added_at INTEGER NOT NULL, PRIMARY KEY(project_id, asset_id)) STRICT, WITHOUT ROWID;
CREATE INDEX project_assets_asset ON project_assets(asset_id);

-- `smart` : une recherche enregistrée. Un album supprimé reste ici pour pouvoir annuler.
CREATE TABLE collections(
  seq INTEGER PRIMARY KEY, id TEXT NOT NULL UNIQUE, project_id TEXT REFERENCES projects(id),
  name TEXT NOT NULL, kind TEXT NOT NULL CHECK(kind IN ('manual', 'smart')), query_json TEXT,
  version INTEGER NOT NULL DEFAULT 1, removed_at INTEGER, created_at INTEGER NOT NULL) STRICT;
CREATE TABLE collection_assets(
  collection_id TEXT NOT NULL REFERENCES collections(id),
  asset_id TEXT NOT NULL REFERENCES assets(id), added_at INTEGER NOT NULL,
  PRIMARY KEY(collection_id, asset_id)) STRICT, WITHOUT ROWID;
CREATE INDEX collection_assets_asset ON collection_assets(asset_id);

CREATE TABLE tags(
  seq INTEGER PRIMARY KEY, id TEXT NOT NULL UNIQUE, name TEXT NOT NULL,
  name_key TEXT NOT NULL UNIQUE) STRICT;
CREATE TABLE asset_tags(
  asset_id TEXT NOT NULL REFERENCES assets(id), tag_id TEXT NOT NULL REFERENCES tags(id),
  PRIMARY KEY(asset_id, tag_id)) STRICT, WITHOUT ROWID;
CREATE INDEX asset_tags_tag ON asset_tags(tag_id);

-- Mesures de tri. Vides si la photo n'a pas pu être mesurée. Aucune donnée sur les personnes.
CREATE TABLE diagnostics(
  asset_id TEXT PRIMARY KEY REFERENCES assets(id), version INTEGER NOT NULL,
  sharpness REAL, brightness REAL, black REAL, white REAL, fingerprint TEXT, colours TEXT,
  blurry INTEGER NOT NULL DEFAULT 0, dark INTEGER NOT NULL DEFAULT 0,
  bright INTEGER NOT NULL DEFAULT 0, created_at INTEGER NOT NULL) STRICT;

-- Groupes que l'utilisateur a déclarés différents.
CREATE TABLE dismissed(
  seq INTEGER PRIMARY KEY, members TEXT NOT NULL, created_at INTEGER NOT NULL) STRICT;

CREATE TABLE settings(
  key TEXT PRIMARY KEY, value_json TEXT NOT NULL, schema_version INTEGER NOT NULL,
  updated_at INTEGER NOT NULL) STRICT;
