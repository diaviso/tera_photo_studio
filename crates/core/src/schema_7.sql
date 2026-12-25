-- Un travail peut passer devant les autres : le plus grand rang d'abord, puis l'ordre d'arrivée.
ALTER TABLE jobs ADD COLUMN rank INTEGER NOT NULL DEFAULT 0;

-- Filigranes. `spec` : texte ou logo, place, taille, opacité (JSON). `pixels` : le logo, sur
-- 4 octets par pixel. Un filigrane retiré reste lisible par les exports déjà demandés.
CREATE TABLE watermarks(
  seq INTEGER PRIMARY KEY, id TEXT NOT NULL UNIQUE, spec TEXT NOT NULL,
  width INTEGER, height INTEGER, pixels BLOB,
  created_at INTEGER NOT NULL, removed_at INTEGER,
  CHECK((pixels IS NULL) = (width IS NULL) AND (pixels IS NULL) = (height IS NULL))) STRICT;
