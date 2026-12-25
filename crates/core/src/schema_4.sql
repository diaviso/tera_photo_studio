-- Raison d'une étape : retouche, changement de mode, ou variante née en quittant le mode
-- Documentaire. L'étape documentaire reste telle quelle dans l'historique.
ALTER TABLE revisions ADD COLUMN kind TEXT NOT NULL DEFAULT 'edit'
  CHECK(kind IN ('edit', 'mode', 'variant'));

-- Ce qu'un détecteur a trouvé, à part de ce que l'utilisateur a dit (`coverage`). Le masque est
-- le fichier `catalog/masks/<empreinte>.mask` ; sans lui, toute la photo est protégée.
CREATE TABLE people(
  asset_id TEXT PRIMARY KEY REFERENCES assets(id),
  state TEXT NOT NULL CHECK(state IN ('RELIABLE', 'NONE_FOUND', 'UNCERTAIN')),
  reasons TEXT NOT NULL, detector TEXT NOT NULL, mask_sha256 TEXT,
  found_at INTEGER NOT NULL) STRICT;
CREATE INDEX people_mask ON people(mask_sha256);

-- Zones confirmées par l'utilisateur : le masque retenu, et ce qu'il a ajouté à la main (JSON).
ALTER TABLE coverage ADD COLUMN mask_sha256 TEXT;
ALTER TABLE coverage ADD COLUMN added TEXT;

-- Pixels protégés au moment du contrôle, masque utilisé, écarts mesurés (JSON).
ALTER TABLE guards ADD COLUMN zone TEXT NOT NULL DEFAULT 'whole'
  CHECK(zone IN ('whole', 'people', 'nobody'));
ALTER TABLE guards ADD COLUMN mask_sha256 TEXT;
ALTER TABLE guards ADD COLUMN drift TEXT;
-- Jusqu'ici, seule l'absence de personne pouvait être confirmée.
UPDATE guards SET zone = 'nobody' WHERE coverage = 'CONFIRMED';

-- Avis de l'utilisateur sur un résultat à vérifier, lié à l'empreinte de ce résultat.
CREATE TABLE reviews(
  seq INTEGER PRIMARY KEY, guard_id TEXT NOT NULL REFERENCES guards(id),
  artifact_hash TEXT NOT NULL, accepted INTEGER NOT NULL, reviewed_at INTEGER NOT NULL) STRICT;
CREATE INDEX reviews_guard ON reviews(guard_id);

-- Moteur qui a calculé ce résultat (JSON) : nom, version, empreinte. Vide avant la 0.4.
ALTER TABLE artifacts ADD COLUMN engine TEXT;
-- Recette suivie sur les personnes délimitées, quand elle était plus douce (JSON).
ALTER TABLE artifacts ADD COLUMN people_json TEXT;

-- Rapport de provenance demandé à côté du fichier.
ALTER TABLE exports ADD COLUMN provenance INTEGER NOT NULL DEFAULT 0;
