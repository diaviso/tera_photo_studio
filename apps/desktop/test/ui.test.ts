/** Contrôles de l'interface sans fenêtre : textes, géométrie, couleurs. */

import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { spoken } from "../src/api.ts";
import { en } from "../src/en.ts";
import { fr } from "../src/fr.ts";
import { example, USUAL as NAME, problem, sizeAfter } from "../src/panels/naming.ts";
import { decoded, drawn, finer, framed, sensible, tinted, USUAL } from "../src/people/zones.ts";
import { pull, shaped, shift } from "../src/retouch/crop.ts";
import { added, moved, STRAIGHT, straight, value } from "../src/retouch/curve.ts";
import { inverse, through } from "../src/retouch/place.ts";
import { mirrored, read, rotated, turns, without, write } from "../src/retouch/recipe.ts";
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
  const folders = ["core", "export_guard", "image_core", "people", "platform"].map(
    (c) => `crates/${c}/src`,
  );
  for (const text of [...folders, "workers/image_worker/src"].flatMap((f) => sources(f, ".rs"))) {
    for (const m of text.matchAll(
      /"((?:services|remote|extension|mcp|bench|errors|files|plan|guard|image|formats|export|backup|updates|coverage|provenance)\.[a-z0-9_]+)"/g,
    ))
      if (m[1]) found.add(m[1]);
  }
  // Noms de commandes et mots du journal, qui ne sont pas des messages.
  const others =
    /^(services\.(online|budget|log)|remote\.wait|extension\.(list|inspect|install|disable|remove)|mcp\.(list|register|unregister|discover|call|cancel)|export\.(file|plan|start|cancel|list|reveal)|(guard|provenance)\.get|image\.\w+\.\w+|errors\.source|backup\.(create|list|restore)|updates\.sweep|coverage\.(confirm|get|search|zones))$/;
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
    /^(nav|network|remotestate|cost|services|remote|extension|mcp|bench|state|phase|code|errors|files|image|formats|plan|guard|view|group|section|help|empty|signal|recipe|hue|suggest|step|stepstate|port|answer|metric|profile|fault|flow)\.|^style\.[\w-]+-\d|_one$|^jobs\.(remote|benchmark)$|^jobs\.(import|analyze|upscale|develop|export|relink|people)$|^backup\.(damaged|too_recent|no_manifest)$|^updates\.(altered|installer_missing|network|no_address|no_copy|no_key|not_newer|outdated|unknown)$|^library\.(missing|changed)$|^(jobs|studio)\.(import|upscale|export|black|grey|white)$|^report\.|^crop\.handle_|^zones\.(linear|radial|brush|similar|sky)$|^export\.(about|mark|frame)_|^mark\.(top|bottom)_|^mark\.center$|^jobs\.sheet$|^coverage\.|^(protection|people)\.\w+$|^(mode|enhance|models|modelstate|license)\.\w+$|^provenance\.(raw_developed|enlarged|reduced|enhanced)$/;
  const unused = Object.keys(fr).filter((k) => !dynamic.test(k) && !all.includes(`"${k}"`));
  // L'export prévient des limites d'un format par un message du cœur.
  assert.deepEqual(unused, ["export.too_large_for_jpeg", "export.too_large_for_webp"]);
  // Toute rubrique d'aide écrite est montrée.
  const written = Object.keys(fr).filter((k) => /^help\.\w+_text$/.test(k));
  const hidden = written.filter((k) => !all.includes(`{ id: "${k.slice(5, -5)}", icon:`));
  assert.deepEqual(hidden, []);
  // Un style livré porte le même nom dans son fichier et à l'écran.
  const shipped = sources("crates/core/presets", ".terapreset").flatMap((text) => {
    const { id, name, description } = JSON.parse(text);
    return [
      [`style.${id}`, name],
      [`style.${id}_text`, description],
    ];
  });
  const named = Object.entries(fr).filter(([k]) => /^style\.[\w-]+-\d/.test(k));
  assert.deepEqual(Object.fromEntries(shipped), Object.fromEntries(named));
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
            const seen = geometry.visible(image, view, reference, screen);
            const light = geometry.lighter(seen, 1.5);
            assert.ok(light.output.width * light.output.height <= 810_000);
            assert.ok(light.output.width <= seen.output.width);
            for (const v of [seen, light, geometry.overview(image)]) {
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

test("tout réglage de la recette a un nom", () => {
  const contract = readFileSync(join(root, "contracts/generated/protocol.ts"), "utf8");
  const body = contract.match(/export interface Adjustments \{([\s\S]*?)\n\}/)?.[1] ?? "";
  const names = [...body.matchAll(/^(\w+)\??:/gm)].map((m) => m[1] ?? "");
  assert.ok(names.length > 25);
  const missing = names.filter((n) => !Object.hasOwn(fr, `recipe.${n}`));
  // La courbe et le grain ont un nom de groupe ; la version de la recette ne se montre pas.
  assert.deepEqual(missing, []);
});

test("recette : lire et écrire un réglage par son nom", () => {
  const start = write({}, "hsl.blue.saturation", 30);
  assert.equal(read(start, "hsl.blue.saturation"), 30);
  assert.equal(read(start, "hsl.red.saturation"), undefined);
  assert.equal(read(write({}, "split_tone.shadows.saturation", 9), "split_tone.balance"), 0);
  assert.deepEqual(without(start, ["hsl"]), {});
});

test("nom des fichiers : l'exemple dit ce que le cœur écrira, et ce qu'il refuserait", () => {
  const size = { width: 640, height: 480 };
  const long = example("{index} - {stem} ({width} px)", "décor.png", size, "tiff");
  assert.equal(long, "001 - décor (640 px).tif");
  assert.equal(example("{stem}", "{width}.jpg", size, "png"), "{width}.png");
  assert.equal(example("{stem}", "CON.jpg", null, "jpeg"), "photo CON.jpg");
  assert.equal(example("{stem}. ", "x.jpg", null, "webp"), "x.webp");
  assert.equal(example(NAME, "x.jpg", null, "jpeg"), "x_…x….jpg");
  assert.equal(problem(NAME, true), null);
  assert.equal(problem("Tirage", false), null);
  assert.equal(problem("Tirage", true), "name.same");
  assert.equal(problem(" ", false), "name.empty");
  assert.equal(problem("é".repeat(121), false), "name.too_long");
  for (const bad of ["{nom}", "{stem", "stem}"]) assert.equal(problem(bad, false), "name.braces");
  for (const bad of ["a/b", "..\\{stem}", "x:y", "a?", "a\u0007"])
    assert.equal(problem(bad, false), "name.forbidden");

  const whole = { width: 3000, height: 2000 };
  assert.deepEqual(sizeAfter(whole, null), whole);
  const edge = (pixels: number) => sizeAfter(whole, { mode: "long_edge", pixels });
  assert.deepEqual(edge(300), { width: 300, height: 200 });
  assert.deepEqual(edge(9000), whole);
  const box = { mode: "box", width: 500, height: 500 } as const;
  assert.deepEqual(sizeAfter(whole, { ...box, fit: "contain" }), { width: 500, height: 333 });
  assert.deepEqual(sizeAfter(whole, { ...box, fit: "cover" }), { width: 500, height: 500 });
});

test("endroit le plus touché : montré de près, sans sortir de la photo", () => {
  const image = { width: 6000, height: 4000 };
  const screen = { width: 1200, height: 900 };
  const square = { width: 8 / 6000, height: 8 / 4000 };
  const middle = geometry.closeUp({ x: 0.5, y: 0.5, ...square }, image, screen);
  assert.equal(middle.scale, 2);
  assert.deepEqual([middle.centerX, middle.centerY].map(Math.round), [3004, 2004]);
  const corner = geometry.closeUp({ x: 0, y: 0, ...square }, image, screen);
  assert.deepEqual([corner.centerX, corner.centerY], [300, 225]);
  const all = geometry.closeUp({ x: 0, y: 0, width: 1, height: 1 }, image, screen);
  assert.equal(all.scale, geometry.fitScale(image, screen));
});

test("zones protégées : la carte suit le cadre et le miroir", () => {
  const cells = { width: 4, height: 1, data: Uint8Array.from([0, 0, 255, 255]) };
  const size = { width: 320, height: 80 };
  const same = [1, 0, 0, 0, 1, 0, 0, 0, 1];
  const whole = { x: 0, y: 0, width: 1, height: 1 };
  const ends = (crop: typeof whole, toPhoto: number[]) => {
    const { data } = framed(cells, { crop, toPhoto }, size);
    return [data.at(0), data.at(-1)];
  };
  assert.deepEqual(ends(whole, same), [0, 255]);
  assert.deepEqual(ends(whole, [-1, 0, 1, 0, 1, 0, 0, 0, 1]), [255, 0]);
  assert.deepEqual(ends({ ...whole, width: 0.25 }, same), [0, 0]);
  assert.deepEqual(ends({ ...whole, x: 0.75, width: 0.25 }, same), [255, 255]);
  // Ce qui tombe hors de la photo n'est pas teinté.
  assert.deepEqual(ends(whole, [1, 0, 0.5, 0, 1, 0, 0, 0, 1]), [127.5 + 255 / 160, 0]);
});

test("cadrage : quatre quarts de tour et deux miroirs ne changent rien", () => {
  const near = (a: unknown, b: unknown): void => {
    if (typeof a === "number" && typeof b === "number")
      assert.ok(Math.abs(a - b) < 1e-9, `${a} ${b}`);
    else if (typeof a === "object" && a && b) {
      assert.deepEqual(Object.keys(a).sort(), Object.keys(b).sort());
      for (const [k, v] of Object.entries(a)) near(v, (b as Record<string, unknown>)[k]);
    } else assert.equal(a, b);
  };
  const start = {
    crop: { x: 0.1, y: 0.2, width: 0.5, height: 0.3 },
    rotation_deg: 7,
    perspective: { vertical: 0.1, horizontal: 0.2 },
  };
  for (const clockwise of [true, false]) {
    let a = start as Parameters<typeof rotated>[0];
    for (let i = 0; i < 4; i++) a = rotated(a, clockwise);
    near(a, start);
  }
  near(mirrored(mirrored(start)), { ...start, flip_horizontal: false });
  near(rotated(rotated(start, true), false), start);
  assert.deepEqual(turns(95), { quarter: 1, tilt: 5 });
  assert.deepEqual(turns(-45), { quarter: 0, tilt: -45 });
});

test("zones : tourner la photo ne les déplace pas, l'écran les retrouve", () => {
  const masks = [
    {
      shape: { kind: "linear", from: [0.1, 0.2], to: [0.3, 0.4] },
      invert: false,
      disabled: false,
      adjustments: {},
    },
  ] as unknown as NonNullable<Parameters<typeof rotated>[0]["masks"]>;
  assert.deepEqual(rotated({ masks }, true).masks, masks);
  assert.deepEqual(mirrored({ masks }).masks, masks);
  // Un quart de tour à droite, puis une perspective.
  for (const m of [
    [0, 1, 0, -1, 0, 1, 0, 0, 1],
    [1, 0.1, -0.02, -0.05, 1.1, 0.01, 0.1, -0.2, 1.05],
  ]) {
    const back = inverse(m);
    for (const p of [
      [0.2, 0.7],
      [0.5, 0.5],
      [1, 0],
    ] as [number, number][]) {
      const again = through(back, through(m, p) as [number, number]) as [number, number];
      assert.ok(Math.hypot(again[0] - p[0], again[1] - p[1]) < 1e-9, `${p} ${again}`);
    }
  }
});

test("cadre tiré : il reste dans la photo et garde ses proportions", () => {
  const frame = { width: 3000, height: 2000 };
  const whole = { x: 0, y: 0, width: 1, height: 1 };
  const inside = (c: typeof whole) => {
    assert.ok(c.x >= -1e-9 && c.y >= -1e-9 && c.width > 0 && c.height > 0);
    assert.ok(c.x + c.width <= 1 + 1e-9 && c.y + c.height <= 1 + 1e-9);
  };
  for (const ratio of [1, 1.5, 0.8, 16 / 9]) {
    const c = shaped(whole, ratio, frame);
    inside(c);
    for (const handle of ["n", "s", "e", "w", "ne", "nw", "se", "sw"] as const)
      for (const by of [-0.7, -0.1, 0.2, 0.9]) {
        const p = pull(c, handle, by, by / 2, ratio, frame);
        inside(p);
        const got = (p.width * frame.width) / (p.height * frame.height);
        assert.ok(Math.abs(got - ratio) < 1e-6, `${handle} ${by}`);
      }
  }
  // Un carré l'est au pixel près, même taillé dans un cadre quelconque.
  const square = shaped({ x: 0.03, y: 0.1, width: 0.8007, height: 0.699 }, 1, frame);
  assert.ok(Math.abs(square.width * frame.width - square.height * frame.height) < 1e-6);
  inside(shift({ ...whole, width: 0.4, height: 0.4 }, 3, -3));
  const free = pull({ x: 0.2, y: 0.2, width: 0.6, height: 0.6 }, "se", 0.1, -0.1, null, frame);
  assert.ok(Math.abs(free.width - 0.7) < 1e-9 && Math.abs(free.height - 0.5) < 1e-9);
});

test("courbe : elle passe par ses points et ne redescend jamais entre deux", () => {
  assert.ok(straight(STRAIGHT));
  const points = [
    [0, 0],
    [0.2, 0.1],
    [0.5, 0.7],
    [1, 1],
  ] as [number, number][];
  for (const [x, y] of points) assert.ok(Math.abs(value(points, x) - y) < 1e-9);
  for (let i = 1; i <= 200; i++)
    assert.ok(value(points, i / 200) >= value(points, (i - 1) / 200) - 1e-9);
  const more = added(points, 0.35, 0.4);
  assert.equal(more?.[0].length, 5);
  assert.ok((moved(points, 1, 0.9, 0.1)[1]?.[0] ?? 1) < 0.5);
});

test("la fenêtre a le droit de demander chaque commande du cœur", () => {
  const read = (file: string) => readFileSync(join(root, "apps/desktop/src-tauri", file), "utf8");
  const names = [...read("src/main.rs").matchAll(/^\s+(\w+) = "([\w.]+)",?$/gm)].map((m) => {
    assert.equal(m[1], spoken(m[2] ?? ""));
    return m[1] ?? "";
  });
  const allowed = new Set<string>(JSON.parse(read("capabilities/main.json")).permissions);
  assert.ok(names.length > 50);
  assert.deepEqual(
    names.filter((n) => !allowed.has(`allow-${n.replaceAll("_", "-")}`)),
    [],
  );
});

test("têtes montrées à la main : à la bonne place, dans la photo, jamais trop petites", () => {
  const photo = { width: 4000, height: 2000 };
  const head = drawn({ x: 0.6, y: 0.5 }, { x: 0.4, y: 0.1 }, photo);
  const near = (a: number, b: number) => assert.ok(Math.abs(a - b) < 1e-9, `${a} ${b}`);
  near(head.x, 0.5);
  near(head.y, 0.3);
  // Demi-tailles en part du grand côté : 400 et 400 pixels sur 4000.
  near(head.halfWidth, 0.1);
  near(head.halfHeight, 0.1);
  assert.deepEqual(drawn({ x: 0.2, y: 0.2 }, { x: 0.2, y: 0.2 }, photo), {
    x: 0.2,
    y: 0.2,
    ...USUAL,
  });
  const kept = sensible({ x: -1, y: 3, halfWidth: 0, halfHeight: 9 });
  assert.deepEqual([kept.x, kept.y], [0, 1]);
  assert.ok(kept.halfWidth > 0 && kept.halfHeight <= 0.5);
});

test("voile : rien hors des zones, un trait au bord, pas de trait au bord de la photo", () => {
  const data = new Uint8Array(25);
  for (const y of [0, 1, 2, 3]) for (const x of [1, 2, 3]) data[y * 5 + x] = 255;
  const cells = decoded({
    width: 5,
    height: 5,
    cells: btoa(String.fromCharCode(...data)),
  });
  const alpha = (x: number, y: number) => tinted(cells, [1, 2, 3])[(y * 5 + x) * 4 + 3] ?? 0;
  assert.equal(alpha(0, 0), 0);
  assert.equal(alpha(2, 4), 0);
  assert.equal(alpha(2, 0), alpha(2, 1));
  assert.ok(alpha(1, 1) > alpha(2, 1) && alpha(2, 1) > 0);
  assert.ok(alpha(2, 3) > alpha(2, 1));
  const smooth = finer(cells, 4);
  assert.deepEqual([smooth.width, smooth.height, smooth.data.length], [20, 20, 400]);
  assert.equal(smooth.data[9 * 20 + 10], 255);
  assert.equal(smooth.data[0], 0);
  const between = smooth.data[9 * 20 + 4] ?? 0;
  assert.ok(between > 0 && between < 255);
});
