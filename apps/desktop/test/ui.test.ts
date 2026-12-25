/** Contrôles de l'interface sans fenêtre : textes, géométrie, couleurs. */

import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { en } from "../src/en.ts";
import { fr } from "../src/fr.ts";
import * as geometry from "../src/view.ts";

const root = fileURLToPath(new URL("../../..", import.meta.url));

function sources(folder: string, extension: string): string[] {
  return readdirSync(join(root, folder), { recursive: true, encoding: "utf8" })
    .filter((f) => f.endsWith(extension))
    .map((f) => readFileSync(join(root, folder, f), "utf8"));
}

test("les deux langues ont les mêmes textes, avec les mêmes valeurs", () => {
  assert.deepEqual(Object.keys(en).sort(), Object.keys(fr).sort());
  const slots = (s: string) => (s.match(/\{\w+\}/g) ?? []).sort();
  for (const [key, french] of Object.entries(fr)) {
    const english = en[key as keyof typeof en];
    assert.ok(french.trim() && english.trim(), key);
    assert.deepEqual(slots(english), slots(french), key);
  }
});

test("tout message du cœur est traduit", () => {
  const found = new Set<string>();
  const folders = ["core", "export_guard", "image_core", "platform"].map((c) => `crates/${c}/src`);
  for (const text of [...folders, "workers/image_worker/src"].flatMap((f) => sources(f, ".rs"))) {
    for (const m of text.matchAll(
      /"((?:errors|files|plan|guard|image|formats|export|backup)\.[a-z0-9_]+)"/g,
    ))
      if (m[1]) found.add(m[1]);
  }
  // Noms de commandes et mots du journal, qui ne sont pas des messages.
  const others =
    /^(export\.(file|plan|start|cancel|list|reveal)|guard\.get|image\.\w+\.\w+|errors\.source|backup\.(create|list|restore))$/;
  const missing = [...found].filter((k) => !others.test(k) && !Object.hasOwn(fr, k));
  assert.ok(found.size > 40);
  assert.deepEqual(missing, []);
});

test("aucun texte ne reste sans usage", () => {
  const code = [
    ...sources("apps/desktop/src", ".tsx"),
    ...sources("apps/desktop/src", ".ts"),
  ].filter((t) => !t.includes('"nav.label": '));
  const all = code.join("\n");
  // Familles composées à l'exécution : `state.${…}`, ou envoyées par le cœur.
  const dynamic =
    /^(nav|state|phase|code|errors|files|image|formats|plan|guard|view|group|section|help|empty|signal)\.|_one$|^jobs\.(import|analyze|upscale|export|relink)$|^backup\.(damaged|too_recent|no_manifest)$|^library\.(missing|changed)$|^(jobs|studio)\.(import|upscale|export|black|grey|white)$|^report\./;
  const unused = Object.keys(fr).filter((k) => !dynamic.test(k) && !all.includes(`"${k}"`));
  // L'export prévient de la limite du JPEG par un message du cœur.
  assert.deepEqual(unused, ["export.too_large_for_jpeg"]);
});

test("cadrage : l'image reste à l'écran et le point visé ne bouge pas", () => {
  const image = { width: 6000, height: 4000 };
  const screen = { width: 1200, height: 900 };
  const fit = geometry.fit(image, screen);
  assert.equal(fit.scale, 0.2);
  assert.equal(geometry.fit({ width: 100, height: 50 }, screen).scale, 1);
  const under = (v: geometry.View, x: number, y: number) => [
    v.centerX + (x - screen.width / 2) / v.scale,
    v.centerY + (y - screen.height / 2) / v.scale,
  ];
  let view = fit;
  const target = under(view, 700, 500);
  for (let i = 0; i < 8; i++) view = geometry.zoomAt(view, 1.3, 700, 500, image, screen);
  under(view, 700, 500).forEach((v, i) => {
    assert.ok(Math.abs(v - (target[i] ?? 0)) < 1e-6);
  });
  const far = geometry.settle({ scale: 1, centerX: -5000, centerY: 1e6 }, image, screen);
  assert.deepEqual([far.centerX, far.centerY], [600, 3550]);
  assert.equal(geometry.settle({ ...fit, scale: 99 }, image, screen).scale, geometry.MAX_SCALE);
});

test("demandes d'aperçu : dans l'image, jamais agrandies, jamais trop grandes", () => {
  const screens = [
    { width: 1, height: 1 },
    { width: 900, height: 500 },
    { width: 7680, height: 4320 },
  ];
  const images = [
    { width: 1, height: 1 },
    { width: 1, height: 5000 },
    { width: 20_000, height: 24 },
    { width: 640, height: 480 },
    { width: 18_000, height: 12_000 },
  ];
  for (const image of images)
    for (const screen of screens)
      for (const factor of [1, 2, 8])
        for (const scale of [0, 0.3, 1, 5, 16]) {
          const reference = { width: image.width * factor, height: image.height * factor };
          for (const at of [0, 0.5, 1]) {
            const wish = { scale, centerX: reference.width * at, centerY: reference.height * at };
            const view = geometry.settle(wish, reference, screen);
            for (const v of [
              geometry.visible(image, view, reference, screen),
              geometry.overview(image),
            ]) {
              const where = JSON.stringify([image, screen, factor, scale, v]);
              assert.ok(v.x >= 0 && v.y >= 0, where);
              assert.ok(v.x + v.size.width <= image.width, where);
              assert.ok(v.y + v.size.height <= image.height, where);
              assert.ok(v.output.width >= 1 && v.output.width <= v.size.width, where);
              assert.ok(v.output.height >= 1 && v.output.height <= v.size.height, where);
              assert.ok(v.output.width * v.output.height <= 3840 * 2400, where);
              for (const n of [v.x, v.y, ...Object.values(v.size), ...Object.values(v.output)])
                assert.ok(Number.isInteger(n), where);
            }
          }
        }
});

test("une zone affichée retombe exactement à sa place", () => {
  const image = { width: 4000, height: 3000 };
  const original = { width: 1000, height: 750 };
  const screen = { width: 800, height: 600 };
  const view = { scale: 0.5, centerX: 2000, centerY: 1500 };
  const whole = { x: 0, y: 0, width: 1000, height: 750 };
  assert.deepEqual(geometry.place(whole, original, view, image, screen), {
    x: -600,
    y: -450,
    width: 2000,
    height: 1500,
  });
});

test("contrastes lisibles dans les deux thèmes (WCAG AA)", () => {
  const css = readFileSync(join(root, "apps/desktop/src/styles.css"), "utf8");
  const [dark, light] = [
    css.split(':root[data-theme="light"]')[0],
    css.split('[data-theme="light"]')[1],
  ];
  const luminance = (hex: string) => {
    const long = hex.length === 4 ? hex.replace(/[^#]/g, "$&$&") : hex;
    const [r = 0, g = 0, b = 0] = [1, 3, 5].map((i) => {
      const v = Number.parseInt(long.slice(i, i + 2), 16) / 255;
      return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
    });
    return 0.2126 * r + 0.7152 * g + 0.0722 * b;
  };
  for (const theme of [dark, light]) {
    const block = theme?.split("}")[0] ?? "";
    const colour = (name: string) => {
      const found = block.match(new RegExp(`--${name}: (#[0-9a-f]+);`))?.[1];
      assert.ok(found, name);
      return luminance(found);
    };
    const contrast = (a: string, b: string) => {
      const [x, y] = [colour(a), colour(b)];
      return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
    };
    const washes = ["accent-wash", "import-wash", "upscale-wash", "export-wash", "sort-wash"];
    for (const back of ["canvas", "surface", "elevated", ...washes])
      for (const front of ["text", "muted", "accent", "warning", "danger", "success"])
        assert.ok(contrast(front, back) >= 4.5, `${front} sur ${back} : ${contrast(front, back)}`);
    // Une couleur par action : lisible en texte, sur son propre fond et sous le texte d'un bouton.
    for (const hue of ["import", "upscale", "export", "sort"]) {
      for (const back of ["canvas", "surface", "elevated", `${hue}-wash`])
        assert.ok(contrast(hue, back) >= 4.5, `${hue} sur ${back} : ${contrast(hue, back)}`);
      assert.ok(contrast("on-accent", hue) >= 4.5, hue);
    }
    assert.ok(contrast("on-accent", "accent") >= 4.5);
    // Contour des champs et anneau de sélection : 3 pour 1.
    for (const back of ["canvas", "surface", "elevated"])
      for (const front of ["control", "focus", "star"])
        assert.ok(contrast(front, back) >= 3, `${front} sur ${back} : ${contrast(front, back)}`);
  }
});
