/** Nom des fichiers exportés : du texte, et des morceaux que le cœur remplit. Purs calculs ;
 * l'écran montre d'avance ce que `names.rs` écrira, le cœur reste seul juge. */

import type { PixelSize, RenditionSpec } from "@teraphoto/contracts";
import type { Key } from "../i18n.ts";

export const USUAL = "{stem}_{width}x{height}";
export const PIECES = [
  ["{stem}", "name.stem"],
  ["{index}", "name.index"],
  ["{width}", "name.width"],
  ["{height}", "name.height"],
] as const;
const MOST = 120;
/** Longueur gardée par le cœur, sans l'extension. */
const KEPT = 150;

const plain = (template: string) =>
  PIECES.reduce((text, [piece]) => text.replaceAll(piece, ""), template);

/** Ce qui empêche ce nom ; `null` s'il convient. */
export function problem(template: string, many: boolean): Key | null {
  if (template.trim() === "") return "name.empty";
  if ([...template].length > MOST) return "name.too_long";
  const text = plain(template);
  if (/[{}]/.test(text)) return "name.braces";
  if (/[<>:"/\\|?*]|\p{Cc}/u.test(text)) return "name.forbidden";
  if (many && !template.includes("{stem}") && !template.includes("{index}")) return "name.same";
  return null;
}

/** Taille du fichier : un export réduit, il n'étire pas, sauf vers un format exact. */
export function sizeAfter(whole: PixelSize, wanted: RenditionSpec["dimension"]): PixelSize {
  const { width, height } = whole;
  if (wanted?.mode === "box" && (wanted.fit === "cover" || wanted.fit === "pad"))
    return { width: wanted.width, height: wanted.height };
  const by =
    wanted?.mode === "long_edge"
      ? wanted.pixels / Math.max(width, height)
      : wanted?.mode === "box"
        ? Math.min(wanted.width / width, wanted.height / height)
        : 1;
  const side = (n: number) => Math.max(1, Math.round(n * Math.min(1, by)));
  return { width: side(width), height: side(height) };
}

const EXTENSIONS = { jpeg: "jpg", png: "png", tiff: "tif", webp: "webp" };

/** Premier fichier tel qu'il s'appellera ; une taille inconnue reste en points. */
export function example(
  template: string,
  file: string,
  size: PixelSize | null,
  format: keyof typeof EXTENSIONS,
): string {
  const dot = file.lastIndexOf(".");
  const stem = dot > 0 ? file.slice(0, dot) : file;
  const name = template
    .replaceAll("{width}", `${size?.width ?? "…"}`)
    .replaceAll("{height}", `${size?.height ?? "…"}`)
    .replaceAll("{index}", "001")
    // En dernier, et sans relire ce qu'il contient : un nom peut porter une accolade ou un « $ ».
    .replaceAll("{stem}", () => stem);
  const safe = [...name.replace(/[<>:"/\\|?*]|\p{Cc}/gu, "_")]
    .slice(0, KEPT)
    .join("")
    .replace(/[ .]+$/, "")
    .trimStart();
  const reserved = /^(con|prn|aux|nul|conin\$|conout\$|(com|lpt)[0-9¹²³])\s*(\.|$)/i.test(safe);
  return `${safe === "" || reserved ? `photo ${safe}`.trimEnd() : safe}.${EXTENSIONS[format]}`;
}
