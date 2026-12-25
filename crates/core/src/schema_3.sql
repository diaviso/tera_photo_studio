-- Lumière notée par l'appareil, en kelvins : fichiers RAW seulement.
ALTER TABLE assets ADD COLUMN shot_kelvin REAL;
-- Tenus à jour par le cœur : la recette courante change la photo ; recette que montre
-- la vignette, et nombre de fois qu'elle a changé.
ALTER TABLE assets ADD COLUMN edited INTEGER NOT NULL DEFAULT 0;
ALTER TABLE assets ADD COLUMN thumb_hash TEXT NOT NULL DEFAULT '';
ALTER TABLE assets ADD COLUMN thumb_version INTEGER NOT NULL DEFAULT 0;
CREATE INDEX revisions_asset ON revisions(asset_id);
CREATE INDEX artifacts_revision ON artifacts(revision_id);

-- Présence de personnes (ADR-12). Aucune ligne : on ne sait pas.
CREATE TABLE coverage(
  asset_id TEXT PRIMARY KEY REFERENCES assets(id), state TEXT NOT NULL,
  nobody INTEGER NOT NULL DEFAULT 0, confirmed_at INTEGER) STRICT;

-- Tables de couleurs importées. Une table retirée reste tant qu'une recette s'en sert.
CREATE TABLE profiles(
  seq INTEGER PRIMARY KEY, id TEXT NOT NULL UNIQUE, name TEXT NOT NULL,
  sha256 TEXT NOT NULL UNIQUE, skin_shift REAL NOT NULL, data BLOB NOT NULL,
  imported_at INTEGER NOT NULL, removed_at INTEGER) STRICT;
