-- Styles personnels : le fichier `.terapreset` complet, tel qu'il s'exporte. Les styles
-- livrés sont dans l'application, pas ici.
CREATE TABLE presets(
  id TEXT PRIMARY KEY, preset_json TEXT NOT NULL,
  created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL) STRICT;
-- Styles favoris, livrés ou personnels.
CREATE TABLE preset_favorites(id TEXT PRIMARY KEY) STRICT;
