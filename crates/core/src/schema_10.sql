-- Étape nommée : le nom s'ajoute à l'étape, sa recette ne change pas.
ALTER TABLE revisions ADD COLUMN name TEXT;

-- Variantes : plusieurs retouches du même original, sans copie de fichier. Une seule est ouverte :
-- c'est la recette courante de la photo. `revision_id` : où en était celle que l'on a quittée.
-- Une photo sans ligne n'a qu'une retouche. `name` vide : la retouche d'origine.
CREATE TABLE variants(
  seq INTEGER PRIMARY KEY, id TEXT NOT NULL UNIQUE,
  asset_id TEXT NOT NULL REFERENCES assets(id), name TEXT,
  revision_id TEXT NOT NULL REFERENCES revisions(id), open INTEGER NOT NULL,
  created_at INTEGER NOT NULL, removed_at INTEGER) STRICT;
CREATE INDEX variants_by_asset ON variants(asset_id, seq);
CREATE UNIQUE INDEX variants_open ON variants(asset_id) WHERE open = 1;
