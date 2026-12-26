/** Réparer : effacer une poussière, une rayure ou un détail, au pinceau. La matière vient
 * toujours d'un autre endroit de la même photo. */

import type { Adjustments, Repair } from "@teraphoto/contracts";
import { type PointerEvent, useState } from "react";
import { useText } from "../i18n.ts";
import { Dial, forbidden } from "../retouch/dial.tsx";
import { Pin } from "../retouch/pin.tsx";
import { mapping, type Spot } from "../retouch/place.ts";
import { limitOf, without } from "../retouch/recipe.ts";
import { adjust, useSession } from "../retouch/session.ts";
import { useStore, value } from "../store.ts";
import { Button, IconButton, Panel, Segments } from "../ui.tsx";
import type { Place } from "../viewer.tsx";
import { Protection } from "./retouch.tsx";

const MOST = 300;
/** Pinceau en main. */
const tool = value({ kind: "heal" as Repair["kind"], radius: 0.01, feather: 0.3 });
/** Réparation montrée ; `null` : on peint. */
const chosen = value<number | null>(null);
/** Ouverte depuis sa pastille : le clavier reste sur la photo. */
const byPin = value(false);
/** Trait en cours. */
const painting = value<Spot[] | null>(null);
/** Endroit copié, choisi sur la photo ; il suit ensuite chaque trait à la même distance. */
const origin = value<Spot | null>(null);
/** Le prochain clic choisit l'endroit à copier. */
const aiming = value(false);

const repairs = (a: Adjustments): Repair[] => (a.repairs ?? []) as Repair[];
const store = (change: (all: Repair[]) => Repair[]) =>
  adjust((a) => {
    const next = change(repairs(a));
    return next.length ? { ...a, repairs: next as [Repair, ...Repair[]] } : without(a, ["repairs"]);
  });
const edit = (at: number, change: Partial<Repair>) =>
  store((all) => all.map((r, i) => (i === at ? { ...r, ...change } : r)));

const within = (v: number) => Math.min(Math.max(v, -1), 1);
/** Milieu d'un trait : c'est là que se pose sa poignée. */
const middle = (r: Repair) => r.points[Math.floor(r.points.length / 2)] as Spot;

export function RepairPanel() {
  const t = useText();
  const s = useSession();
  const { kind, radius, feather } = useStore(tool);
  const at = useStore(chosen);
  const from = useStore(origin);
  const aims = useStore(aiming);
  if (!s) return null;
  if (forbidden(limitOf(s.saved.limits, "repairs")))
    return (
      <Panel title={t("repair.title")} id="repair" icon="heal">
        <p className="note">{t("repair.locked")}</p>
        <Protection s={s} />
      </Panel>
    );
  const all = repairs(s.draft);
  const one = at === null ? undefined : all[at];
  const remove = (i: number) => {
    store((list) => list.filter((_, n) => n !== i));
    chosen.set(null);
  };
  const size = (n: number) =>
    one && at !== null
      ? edit(at, { radius: n / 200 })
      : tool.update((b) => ({ ...b, radius: n / 200 }));
  const soft = (n: number) =>
    one && at !== null
      ? edit(at, { feather: n / 100 })
      : tool.update((b) => ({ ...b, feather: n / 100 }));
  return (
    <Panel title={t("repair.title")} id="repair" icon="heal">
      <p className="note">{t("repair.help")}</p>
      <Segments<Repair["kind"]>
        label={t("repair.kind")}
        id="repair-kind"
        value={one?.kind ?? kind}
        onChange={(k) =>
          one && at !== null ? edit(at, { kind: k }) : tool.update((b) => ({ ...b, kind: k }))
        }
        options={[
          { value: "heal", label: t("repair.heal"), icon: "heal" },
          { value: "clone", label: t("repair.clone"), icon: "copy" },
        ]}
      />
      <p className="note">
        {t((one?.kind ?? kind) === "heal" ? "repair.heal_help" : "repair.clone_help")}
      </p>
      <Dial
        id="repair-size"
        label={t("repair.size")}
        value={(one?.radius ?? radius) * 200}
        neutral={2}
        range={{ min: 0.1, max: 20 }}
        step={0.1}
        onChange={size}
      />
      <Dial
        id="repair-feather"
        label={t("repair.feather")}
        value={(one?.feather ?? feather) * 100}
        neutral={30}
        range={{ min: 0, max: 100 }}
        onChange={soft}
      />
      {one && at !== null && (
        <Dial
          id="repair-opacity"
          label={t("repair.opacity")}
          value={one.opacity * 100}
          neutral={100}
          range={{ min: 0, max: 100 }}
          onChange={(n) => edit(at, { opacity: n / 100 })}
        />
      )}
      {!one && (
        <div className="tools">
          <Button
            icon="target"
            id="repair-aim"
            pressed={aims}
            onClick={() => aiming.update((v) => !v)}
          >
            {t("repair.aim")}
          </Button>
          {from && (
            <Button icon="undo" id="repair-auto" onClick={() => origin.set(null)}>
              {t("repair.auto")}
            </Button>
          )}
        </div>
      )}
      {aims && !one && <p className="note">{t("repair.aiming")}</p>}
      {!one && kind === "clone" && !from && !aims && (
        <p className="note">{t("repair.auto_note")}</p>
      )}
      {all.length > 0 && (
        <>
          <h4>{t("repair.count", { n: all.length })}</h4>
          <ul className="zone-list" aria-label={t("repair.title")}>
            {all.map((r, i) => (
              // biome-ignore lint/suspicious/noArrayIndexKey: une réparation n'a que son rang.
              <li key={i} data-current={i === at} data-off={r.disabled}>
                <button
                  type="button"
                  className="zone-open"
                  aria-pressed={i === at}
                  onClick={() => {
                    byPin.set(false);
                    chosen.set(i === at ? null : i);
                  }}
                >
                  {t("repair.name", { kind: t(`repair.${r.kind}`), n: i + 1 })}
                </button>
                <IconButton
                  label={t(r.disabled ? "zones.enable" : "zones.disable")}
                  icon={r.disabled ? "hidden" : "seen"}
                  pressed={!r.disabled}
                  onClick={() => edit(i, { disabled: !r.disabled })}
                />
                <IconButton label={t("repair.remove")} icon="trash" onClick={() => remove(i)} />
              </li>
            ))}
          </ul>
          <Button
            icon="trash"
            id="repair-clear"
            onClick={() => {
              chosen.set(null);
              store(() => []);
            }}
          >
            {t("repair.clear")}
          </Button>
        </>
      )}
      {one && (
        <Button icon="brush" id="repair-paint" onClick={() => chosen.set(null)}>
          {t("repair.paint")}
        </Button>
      )}
      <p className="note">{t("repair.said")}</p>
    </Panel>
  );
}

/** Pinceau posé sur la photo, et poignées de la réparation choisie. */
export function RepairFrame({ place }: { place: Place }) {
  const t = useText();
  const s = useSession();
  const { kind, radius, feather } = useStore(tool);
  const at = useStore(chosen);
  const live = useStore(painting);
  const from = useStore(origin);
  const aims = useStore(aiming);
  const [cursor, setCursor] = useState<Spot | null>(null);
  if (!s || forbidden(limitOf(s.saved.limits, "repairs"))) return null;
  const { w, h, long, seen, out, into } = mapping(s.check, place);
  const all = repairs(s.draft);
  const one = at === null ? undefined : all[at];
  const near = (one?.radius ?? radius) * long;
  const trace = (points: Spot[]) => points.map((p) => out(p).join()).join(" ");

  if (one && at !== null) {
    const centre = middle(one);
    const moved = (r: Repair, dx: number, dy: number, base: Spot): Spot | null => {
      const start = seen(base);
      if (!start) return null;
      const to = into(start[0] + dx, start[1] + dy);
      const c = middle(r);
      return [to[0] - c[0], to[1] - c[1]];
    };
    const source = one.source as Spot | null;
    const there: Spot | null = source && [centre[0] + source[0], centre[1] + source[1]];
    return (
      <>
        <svg className="zone-lines" aria-hidden="true">
          <polyline
            className="paint-live"
            points={trace(one.points as Spot[])}
            strokeWidth={near * 2}
          />
          {there && (
            <>
              <path d={`M${out(centre).join(" ")}L${out(there).join(" ")}`} data-soft="true" />
              <circle cx={out(there)[0]} cy={out(there)[1]} r={near} data-soft="true" />
            </>
          )}
        </svg>
        <Pin
          id="repair-move"
          focus={byPin.get()}
          label={t("repair.pin_move")}
          at={out(centre)}
          value={one}
          onRemove={() => {
            store((list) => list.filter((_, n) => n !== at));
            chosen.set(null);
          }}
          onMove={(r, dx, dy) => {
            const by = moved(r, dx, dy, middle(r));
            if (!by) return;
            const points = r.points.map((p) => [(p[0] ?? 0) + by[0], (p[1] ?? 0) + by[1]]);
            edit(at, { points: points as unknown as Repair["points"] });
          }}
        />
        {there && (
          <Pin
            id="repair-source"
            label={t("repair.pin_source")}
            at={out(there)}
            value={one}
            onMove={(r, dx, dy) => {
              const c = middle(r);
              const old = r.source as Spot;
              const by = moved(r, dx, dy, [c[0] + old[0], c[1] + old[1]]);
              if (by) edit(at, { source: [within(by[0]), within(by[1])] });
            }}
          />
        )}
      </>
    );
  }

  const point = (e: PointerEvent): Spot => {
    const r = e.currentTarget.getBoundingClientRect();
    return into(e.clientX - r.left, e.clientY - r.top);
  };
  const finish = () => {
    const points = painting.get();
    painting.set(null);
    if (!points?.length || all.length >= MOST) return;
    const c = points[Math.floor(points.length / 2)] as Spot;
    const source = from && [within(from[0] - c[0]), within(from[1] - c[1])];
    store((list) => [
      ...list,
      {
        kind,
        points: points as unknown as Repair["points"],
        radius,
        feather,
        opacity: 1,
        source: (source ?? null) as Repair["source"] & (Spot | null),
        disabled: false,
      },
    ]);
  };
  return (
    <>
      <svg
        className="paint"
        role="img"
        aria-label={t("repair.canvas")}
        data-id="repair-canvas"
        onPointerDown={(e) => {
          if (e.button !== 0) return;
          if (aims || e.altKey) {
            origin.set(point(e));
            aiming.set(false);
            return;
          }
          e.currentTarget.setPointerCapture(e.pointerId);
          painting.set([point(e)]);
        }}
        onPointerMove={(e) => {
          const r = e.currentTarget.getBoundingClientRect();
          setCursor([e.clientX - r.left, e.clientY - r.top]);
          const points = painting.get();
          if (!points || points.length >= 2000) return;
          const next = point(e);
          const last = points.at(-1) as Spot;
          const far = Math.hypot((next[0] - last[0]) * w, (next[1] - last[1]) * h);
          if (far >= Math.max(2, near * 0.12)) painting.set([...points, next]);
        }}
        onPointerUp={finish}
        onPointerCancel={() => painting.set(null)}
        onPointerLeave={() => setCursor(null)}
      >
        {live && <polyline className="paint-live" points={trace(live)} strokeWidth={near * 2} />}
        {cursor && <circle className="paint-ring" cx={cursor[0]} cy={cursor[1]} r={near} />}
        {cursor && (
          <circle
            className="paint-ring"
            data-inner="true"
            cx={cursor[0]}
            cy={cursor[1]}
            r={near * (1 - feather)}
          />
        )}
      </svg>
      {from && (
        <Pin
          id="repair-origin"
          label={t("repair.pin_source")}
          at={out(from)}
          value={from}
          onRemove={() => origin.set(null)}
          onMove={(p, dx, dy) => {
            const start = seen(p);
            if (start) origin.set(into(start[0] + dx, start[1] + dy));
          }}
        />
      )}
      {all.map((r, i) => (
        <Pin
          // biome-ignore lint/suspicious/noArrayIndexKey: une réparation n'a que son rang.
          key={i}
          id={`repair-${i + 1}`}
          label={t("repair.name", { kind: t(`repair.${r.kind}`), n: i + 1 })}
          at={out(middle(r))}
          value={r}
          onMove={() => {}}
          onOpen={() => {
            byPin.set(true);
            chosen.set(i);
          }}
        />
      ))}
    </>
  );
}
