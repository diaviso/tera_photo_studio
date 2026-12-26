/** Personnes : ce que l'application a vu, ce que l'on en dit, et le mode de protection. */

import type { HeadZone, IdentityMode, PixelSize, RecipeCheck } from "@teraphoto/contracts";
import { type PointerEvent, useEffect, useMemo, useRef, useState } from "react";
import { jobs } from "../data.ts";
import { type Key, useText } from "../i18n.ts";
import { Icon } from "../icons.tsx";
import { isOver } from "../model.ts";
import {
  answer,
  answering,
  chooseMode,
  direct,
  type People,
  pending,
  people,
  place,
  search,
  veil,
} from "../people/session.ts";
import {
  type Cells,
  drawn,
  finer,
  framed,
  type Spot,
  sensible,
  tinted,
  USUAL,
} from "../people/zones.ts";
import { Pin } from "../retouch/pin.tsx";
import { type Session, useSession } from "../retouch/session.ts";
import { useStore, value } from "../store.ts";
import { Button, IconButton, Panel, Toggle, usePhoto } from "../ui.tsx";
import type { Place } from "../viewer.tsx";

/** Tête en main, par son rang. */
const chosen = value<number | null>(null);
/** On s'apprête à montrer une tête sur la photo. */
const pointing = value(false);
const MOST = 100;

type Look = "searching" | "unsearched" | "reliable" | "none" | "doubt" | "zones" | "nobody";

function look({ item, zones }: People, running: boolean): Look {
  if (item.state === "CONFIRMED") return zones ? "zones" : "nobody";
  if (!item.searched) return running ? "searching" : "unsearched";
  return item.state === "RELIABLE" ? "reliable" : item.state === "NONE_FOUND" ? "none" : "doubt";
}

const GOOD: Look[] = ["reliable", "zones", "nobody"];

function Status({ p, now }: { p: People; now: Look }) {
  const t = useText();
  return (
    <div
      className={`guard ${GOOD.includes(now) ? "good" : ""}`}
      data-id="people-state"
      data-look={now}
      role="status"
    >
      {now === "searching" ? <span className="spinner" /> : <Icon name={ICONS[now]} />}
      <div>
        <strong>{t(`people.${now}`)}</strong>
        <p>{t(`people.${now}_text`)}</p>
        {now === "doubt" && (
          <ul className="reasons">
            {p.item.reasonKeys.map((k) => (
              <li key={k}>{t.message(k)}</li>
            ))}
          </ul>
        )}
      </div>
    </div>
  );
}

const ICONS = {
  unsearched: "analyze",
  reliable: "shield",
  none: "people",
  doubt: "warning",
  zones: "shield",
  nobody: "check",
} as const;

function Heads({ p }: { p: People }) {
  const t = useText();
  const at = useStore(chosen);
  if (p.heads.length === 0) return null;
  return (
    <ul className="zone-list" aria-label={t("people.added")}>
      {p.heads.map((_, i) => (
        // biome-ignore lint/suspicious/noArrayIndexKey: une tête n'a que son rang.
        <li key={i} data-current={i === at}>
          <button
            type="button"
            className="zone-open"
            aria-pressed={i === at}
            onClick={() => chosen.set(i)}
          >
            {t("people.head", { n: i + 1 })}
          </button>
          <IconButton label={t("people.remove")} icon="trash" onClick={() => remove(i)} />
        </li>
      ))}
    </ul>
  );
}

function remove(at: number): void {
  const p = people.get();
  if (!p) return;
  chosen.set(null);
  place(p.heads.filter((_, i) => i !== at));
}

function add(head: HeadZone): void {
  const p = people.get();
  if (!p || p.heads.length >= MOST) return;
  chosen.set(p.heads.length);
  place([...p.heads, head]);
}

const MODES: IdentityMode[] = ["STRICT", "PRO", "DOCUMENTARY"];

function Modes({ s }: { s: Session }) {
  const t = useText();
  const busy = useStore(answering);
  const now = s.saved.limits.identityMode;
  return (
    <fieldset className="modes" disabled={busy}>
      <legend>{t("mode.title")}</legend>
      {MODES.map((m) => (
        <label key={m} data-current={m === now}>
          <input
            type="radio"
            name="mode"
            checked={m === now}
            data-id={`mode-${m.toLowerCase()}`}
            onChange={() => void chooseMode(m)}
          />
          <span>
            <strong>{t(`mode.${m.toLowerCase()}` as Key)}</strong>
            <small>{t(`mode.${m.toLowerCase()}_text` as Key)}</small>
          </span>
        </label>
      ))}
    </fieldset>
  );
}

export function PeoplePanel() {
  const t = useText();
  const s = useSession();
  const p = useStore(people);
  const busy = useStore(answering);
  const waiting = useStore(pointing);
  const shown = useStore(veil);
  const [asked, setAsked] = useState<string | null>(null);
  const searches = useStore(jobs).filter((j) => j.kind === "people" && !isOver(j));
  useEffect(() => () => pointing.set(false), []);
  if (!s || !p) return null;
  const now = look(p, searches.length > 0);
  const again = searches.some((j) => j.jobId === asked);
  const some = p.zones !== null || p.heads.length > 0;
  const undecided =
    now === "none" || now === "doubt" || now === "unsearched" || now === "searching";
  return (
    <Panel title={t("people.title")} id="people" icon="people">
      <Status p={p} now={now} />
      {now !== "nobody" && (
        <div className="stack">
          <Button
            icon="plus"
            id="add-head"
            pressed={waiting}
            disabled={p.heads.length >= MOST}
            onClick={() => pointing.set(!waiting)}
          >
            {t("people.add")}
          </Button>
          {waiting && <p className="note">{t("people.add_help")}</p>}
          <Heads p={p} />
          {p.zones && (
            <Toggle
              id="veil"
              label={t("people.veil")}
              checked={shown}
              onChange={(on) => veil.set(on)}
            />
          )}
        </div>
      )}
      <div className="stack">
        {undecided && some && (
          <>
            {pending(p) && !direct(p) && <p className="note warning">{t("people.not_yet")}</p>}
            <Button
              kind="primary"
              hue="sort"
              icon="check"
              id="confirm-zones"
              busy={busy}
              onClick={() => void answer("zones")}
            >
              {t("people.all_covered")}
            </Button>
          </>
        )}
        {now !== "nobody" && now !== "zones" && (
          <Button
            {...(now === "none" && !some && { kind: "primary" as const, hue: "sort" as const })}
            id="confirm-nobody"
            disabled={busy}
            onClick={() => void answer("nobody")}
          >
            {t("protection.nobody")}
          </Button>
        )}
        {(now === "nobody" || now === "zones") && (
          <Button
            icon="undo"
            id="forget-answer"
            disabled={busy}
            onClick={() => void answer("forget")}
          >
            {t("people.forget")}
          </Button>
        )}
        {now !== "searching" && (
          <Button
            kind="quiet"
            icon="analyze"
            id="search-people"
            busy={again}
            onClick={() => void search([p.assetId]).then(setAsked)}
          >
            {t(p.item.searched ? "people.search_again" : "people.search")}
          </Button>
        )}
      </div>
      <Modes s={s} />
      <p className="note">{t("people.private")}</p>
    </Panel>
  );
}

/** Teinte des zones, choisie loin des couleurs de peau et des ciels. */
const TINT: [number, number, number] = [56, 232, 206];

interface Box {
  left: number;
  top: number;
  width: number;
  height: number;
}

/** Points dessinés pour chaque case de la carte des zones. */
const FINER = 4;

function Veil({ cells, box }: { cells: Cells; box: Box }) {
  const fine = useMemo(() => finer(cells, FINER), [cells]);
  return <Tinted fine={fine} box={box} id="zones" />;
}

/** Zones protégées, posées sur la photo telle qu'elle est retouchée et cadrée. */
export function ProtectedZones(props: { place: Place; size: PixelSize; check: RecipeCheck }) {
  const { place: at, size, check } = props;
  const cells = useStore(people)?.zones;
  const fine = useMemo(() => cells && framed(cells, check, size), [cells, check, size]);
  if (!fine) return null;
  const [width, height] = [size.width * at.scale, size.height * at.scale];
  return <Tinted fine={fine} box={{ left: at.left, top: at.top, width, height }} id="protected" />;
}

function Tinted({ fine, box, id }: { fine: Cells; box: Box; id: string }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const pixels = tinted(fine, TINT) as Uint8ClampedArray<ArrayBuffer>;
    const image = new ImageData(pixels, fine.width, fine.height);
    canvas.current?.getContext("2d")?.putImageData(image, 0, 0);
  }, [fine]);
  return (
    // biome-ignore lint/a11y/noAriaHiddenOnFocusable: ce dessin ne reçoit jamais le clavier.
    <canvas
      ref={canvas}
      className="veil"
      data-id={id}
      width={fine.width}
      height={fine.height}
      style={box}
      aria-hidden="true"
    />
  );
}

/** Zones protégées et têtes ajoutées, dessinées sur la photo entière. */
export function PeopleFrame({ place: at }: { place: Place }) {
  const p = useStore(people);
  const shown = useStore(veil);
  const waiting = useStore(pointing);
  const current = useStore(chosen);
  const size = usePhoto(p?.assetId ?? null)?.summary.size;
  /** La dernière tête vient d'être posée au clavier : les flèches la déplacent aussitôt. */
  const [fresh, setFresh] = useState(-1);
  if (!p || !size) return null;
  const box = {
    left: at.left,
    top: at.top,
    width: size.width * at.scale,
    height: size.height * at.scale,
  };
  const long = Math.max(box.width, box.height);
  return (
    <>
      {shown && p.zones && <Veil cells={p.zones} box={box} />}
      <svg className="zone-lines heads" aria-hidden="true">
        {p.heads.map((h, i) => (
          <ellipse
            // biome-ignore lint/suspicious/noArrayIndexKey: une tête n'a que son rang.
            key={i}
            data-current={i === current}
            cx={box.left + h.x * box.width}
            cy={box.top + h.y * box.height}
            rx={h.halfWidth * long}
            ry={h.halfHeight * long}
          />
        ))}
      </svg>
      {waiting ? (
        <Pointing
          box={box}
          size={size}
          onDone={(head, byHand) => {
            pointing.set(false);
            if (!head) return;
            setFresh(byHand ? -1 : p.heads.length);
            add(head);
          }}
        />
      ) : (
        p.heads.map((h, i) => (
          <HeadPins
            // biome-ignore lint/suspicious/noArrayIndexKey: une tête n'a que son rang.
            key={i}
            head={h}
            at={i}
            box={box}
            current={i === current}
            fresh={i === fresh}
            onMove={(head) => place(p.heads.map((o, n) => (n === i ? sensible(head) : o)))}
          />
        ))
      )}
    </>
  );
}

/** Poignées d'une tête : son centre, puis sa largeur et sa hauteur quand elle est choisie. */
function HeadPins(props: {
  head: HeadZone;
  at: number;
  box: Box;
  current: boolean;
  fresh: boolean;
  onMove: (head: HeadZone) => void;
}) {
  const t = useText();
  const { head: h, at, box, onMove } = props;
  const long = Math.max(box.width, box.height);
  const [x, y] = [box.left + h.x * box.width, box.top + h.y * box.height];
  const name = t("people.head", { n: at + 1 });
  return (
    <>
      <Pin
        id={`head-${at}`}
        label={`${name} : ${t("zones.pin_move")}`}
        at={[x, y]}
        value={h}
        focus={props.fresh}
        onSelect={() => chosen.set(at)}
        onRemove={() => remove(at)}
        onMove={(from, dx, dy) =>
          onMove({ ...from, x: from.x + dx / box.width, y: from.y + dy / box.height })
        }
      />
      {props.current && (
        <>
          <Pin
            id="head-wide"
            label={`${name} : ${t("zones.pin_wide")}`}
            at={[x + h.halfWidth * long, y]}
            value={h}
            onMove={(from, dx) => onMove({ ...from, halfWidth: from.halfWidth + dx / long })}
          />
          <Pin
            id="head-tall"
            label={`${name} : ${t("zones.pin_tall")}`}
            at={[x, y + h.halfHeight * long]}
            value={h}
            onMove={(from, _, dy) => onMove({ ...from, halfHeight: from.halfHeight + dy / long })}
          />
        </>
      )}
    </>
  );
}

/** On entoure une tête d'un geste ; au clavier, Entrée en pose une au milieu. */
function Pointing(props: {
  box: Box;
  size: PixelSize;
  onDone: (head: HeadZone | null, byHand: boolean) => void;
}) {
  const t = useText();
  const { box, size, onDone } = props;
  const [drag, setDrag] = useState<{ from: Spot; to: Spot } | null>(null);
  const surface = useRef<HTMLButtonElement>(null);
  useEffect(() => surface.current?.focus(), []);
  const spot = (e: PointerEvent): Spot => {
    const r = e.currentTarget.getBoundingClientRect();
    return {
      x: (e.clientX - r.left - box.left) / box.width,
      y: (e.clientY - r.top - box.top) / box.height,
    };
  };
  const long = Math.max(box.width, box.height);
  const live = drag && drawn(drag.from, drag.to, size);
  return (
    <button
      ref={surface}
      type="button"
      className="pointing"
      data-id="pointing"
      aria-label={t("people.add_help")}
      onPointerDown={(e) => {
        if (e.button !== 0) return;
        e.currentTarget.setPointerCapture(e.pointerId);
        setDrag({ from: spot(e), to: spot(e) });
      }}
      onPointerMove={(e) => drag && setDrag({ ...drag, to: spot(e) })}
      onPointerUp={() => drag && onDone(drawn(drag.from, drag.to, size), true)}
      onPointerCancel={() => setDrag(null)}
      onKeyDown={(e) => {
        if (e.key === "Enter" || e.key === " ") onDone({ x: 0.5, y: 0.5, ...USUAL }, false);
        else if (e.key === "Escape") onDone(null, false);
        else return;
        e.preventDefault();
        e.stopPropagation();
      }}
    >
      {live && (
        <svg className="zone-lines" aria-hidden="true">
          <ellipse
            cx={box.left + live.x * box.width}
            cy={box.top + live.y * box.height}
            rx={live.halfWidth * long}
            ry={live.halfHeight * long}
          />
        </svg>
      )}
    </button>
  );
}
