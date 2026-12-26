/** Prendre soin de l'application : remettre une sauvegarde, la mettre à jour, demander de l'aide. */

import type { UpdateOffer, UpdaterStatus } from "@teraphoto/contracts";
import { useEffect, useState } from "react";
import { call, reopen } from "../api.ts";
import { type Key, useText } from "../i18n.ts";
import { kept, opened } from "../nav.ts";
import { fail, toast } from "../notices.ts";
import { change, type TextSize, useSettings } from "../settings.ts";
import { Button, Confirm, Panel, Segments, Select, Toggle, useReply } from "../ui.tsx";

/** Un travail à la fois ; son nom, tant qu'il dure. */
function useWork() {
  const [busy, setBusy] = useState<string | null>(null);
  const run = async (id: string, work: () => Promise<void>) => {
    if (busy) return;
    setBusy(id);
    try {
      await work();
    } catch (e) {
      fail(e);
    } finally {
      setBusy(null);
    }
  };
  return { busy, run };
}

/** Survit à la relecture de la page, qui suit une restauration. */
const restored = kept("restored", false);

/** Remet cette copie vérifiée à la place du catalogue. Windows demande l'accord. */
export function PutBack(props: { backupId: string | null; grantId: string | null }) {
  const t = useText();
  const { busy, run } = useWork();
  const start = () =>
    run("restore", async () => {
      const { accepted } = await call("backup.restore", props);
      if (!accepted) return;
      restored.set(true);
      opened.set(null);
      await reopen();
    });
  return (
    <Button icon="undo" id="backup-restore" busy={!!busy} onClick={() => void start()}>
      {t("backup.restore")}
    </Button>
  );
}

/** Dit que la copie est en place, une fois la page relue. */
export function useRestored(): void {
  const t = useText();
  useEffect(() => {
    if (!restored.get()) return;
    restored.set(false);
    toast(t("backup.restored"), "good");
  }, [t]);
}

const SIZES: [TextSize, Key][] = [
  ["usual", "settings.text_usual"],
  ["large", "settings.text_large"],
  ["larger", "settings.text_larger"],
  ["largest", "settings.text_largest"],
];

export function TextChoice() {
  const t = useText();
  return (
    <>
      <Segments<TextSize>
        label={t("settings.text_size")}
        id="text-size"
        value={useSettings().display.textSize ?? "usual"}
        onChange={(textSize) => change("display", { textSize })}
        options={SIZES.map(([value, key]) => ({ value, label: t(key) }))}
      />
      <p className="note">{t("settings.text_note")}</p>
    </>
  );
}

/** Raccourcis d'une seule touche : gênants avec une dictée vocale ou un geste tremblant. */
export function LettersChoice() {
  const t = useText();
  return (
    <Toggle
      label={t("settings.letters")}
      note={t("settings.letters_text")}
      checked={useSettings().display.letters ?? true}
      onChange={(letters) => change("display", { letters })}
      id="letters"
    />
  );
}

const GB = 1024 ** 3;
const MEMORIES = [2, 3, 4, 6, 8, 12, 16, 24, 32, 64];

/** Ce que les calculs peuvent prendre à l'ordinateur. */
export function Power({ ramBytes }: { ramBytes: number }) {
  const t = useText();
  const { engineMemoryBytes, processorOnly } = useSettings().resources;
  const most = (ramBytes * 3) / 4;
  const now = engineMemoryBytes ? Math.round(engineMemoryBytes / GB) : 0;
  const choices = MEMORIES.filter((n) => n * GB <= most || n === 2 || n === now);
  return (
    <Panel title={t("power.title")} id="power" icon="upscale">
      <Toggle
        label={t("power.processor")}
        note={t("power.processor_text")}
        checked={processorOnly ?? false}
        onChange={(processorOnly) => change("resources", { processorOnly })}
        id="processor-only"
      />
      <Select<number>
        label={t("power.memory")}
        id="engine-memory"
        value={now}
        onChange={(n) => change("resources", { engineMemoryBytes: n ? n * GB : null })}
        options={[
          [0, t("power.memory_auto", { n: t.bytes(most) })],
          ...choices.map((n): [number, string] => [n, t.bytes(n * GB)]),
        ]}
      />
      <p className="note">{t("power.memory_text")}</p>
    </Panel>
  );
}

function Offer({ offer }: { offer: UpdateOffer }) {
  const t = useText();
  return (
    <>
      <p>
        <strong>{t("settings.version", { v: offer.version })}</strong>{" "}
        <span className="muted">
          {t.date(offer.publishedAt)} · {t.bytes(offer.sizeBytes)}
        </span>
      </p>
      <p>{offer.notes[t.language]}</p>
    </>
  );
}

export function Updates() {
  const t = useText();
  const { data } = useReply("updates", () => call("updater.status", {}));
  const [found, setFound] = useState<UpdaterStatus | null>(null);
  const { busy, run } = useWork();
  const status = found ?? data;
  const check = (online: boolean) =>
    run(online ? "online" : "file", async () => {
      let grantId: string | null = null;
      if (!online) {
        const ask = { purpose: "update_file", multiple: false } as const;
        grantId = (await call("picker.open", ask)).grants[0]?.grantId ?? null;
        if (!grantId) return;
      }
      const now = await call("updater.check", { grantId });
      setFound(now);
      // Le fichier de la version en service : son installateur vient d'être gardé.
      if (!now.found) toast(t(online ? "updates.none" : "updates.kept_now"), "good");
    });
  const install = (version: string) =>
    run(version, async () => {
      const { started } = await call("updater.install", { version });
      if (started) toast(t("updates.closing"), "info");
    });
  if (!status) return null;
  return (
    <>
      <Panel title={t("section.updates")} id="updates" icon="reset">
        <p>{t("settings.version", { v: status.version })}</p>
        {!status.ready && (
          <p className="note" data-id="updates-closed">
            {t("updates.closed")}
          </p>
        )}
        {status.ready && (
          <>
            <p className="note">{t(status.online ? "updates.text" : "updates.file_only")}</p>
            <div className="row">
              {status.online && (
                <Button
                  kind="primary"
                  icon="search"
                  id="updates-check"
                  busy={busy === "online"}
                  onClick={() => void check(true)}
                >
                  {t("updates.check")}
                </Button>
              )}
              <Button
                icon="folder"
                id="updates-file"
                busy={busy === "file"}
                onClick={() => void check(false)}
              >
                {t("updates.file")}
              </Button>
            </div>
          </>
        )}
        {status.found && (
          <div data-id="updates-found">
            <Offer offer={status.found} />
            <Button
              kind="primary"
              icon="import"
              id="updates-install"
              busy={busy === status.found.version}
              onClick={() => status.found && void install(status.found.version)}
            >
              {t("updates.install")}
            </Button>
          </div>
        )}
      </Panel>
      {status.ready && (
        <Panel title={t("updates.back")} id="updates-back" icon="undo">
          {status.previous ? (
            <>
              <Offer offer={status.previous} />
              <p className="note">{t("updates.back_text")}</p>
              <Button
                icon="undo"
                id="updates-previous"
                busy={busy === status.previous.version}
                onClick={() => status.previous && void install(status.previous.version)}
              >
                {t("updates.back_to", { v: status.previous.version })}
              </Button>
            </>
          ) : (
            <p className="note">{t("updates.no_previous")}</p>
          )}
          {!status.kept && <p className="note">{t("updates.not_kept")}</p>}
        </Panel>
      )}
    </>
  );
}

/** Texte à relire, puis à enregistrer tel quel. */
export function Diagnostic() {
  const t = useText();
  const { busy, run } = useWork();
  const [text, setText] = useState<string | null>(null);
  const [asking, setAsking] = useState(false);
  const read = () =>
    run("read", async () => {
      setText((await call("diagnostics.export", { grantId: null })).text);
    });
  const save = () =>
    run("save", async () => {
      const ask = { purpose: "export_folder", multiple: false } as const;
      const grantId = (await call("picker.open", ask)).grants[0]?.grantId;
      if (!grantId) return;
      const { fileName } = await call("diagnostics.export", { grantId });
      toast(t("diagnostic.saved", { name: fileName ?? "" }), "good");
    });
  const clear = () =>
    run("clear", async () => {
      await call("diagnostics.clear", {});
      setText(null);
      toast(t("diagnostic.cleared"), "good");
    });
  return (
    <Panel title={t("diagnostic.title")} id="diagnostic" icon="info">
      <p className="note">{t("diagnostic.text")}</p>
      <div className="row">
        <Button icon="open" id="diagnostic-read" busy={busy === "read"} onClick={() => void read()}>
          {t("diagnostic.read")}
        </Button>
        <Button
          kind="quiet"
          icon="trash"
          id="diagnostic-clear"
          busy={busy === "clear"}
          onClick={() => setAsking(true)}
        >
          {t("diagnostic.clear")}
        </Button>
      </div>
      {text !== null && (
        <>
          <section
            className="diagnostic"
            aria-label={t("diagnostic.title")}
            // biome-ignore lint/a11y/noNoninteractiveTabindex: le clavier doit pouvoir le faire défiler.
            tabIndex={0}
            data-id="diagnostic-body"
          >
            <pre>{text}</pre>
          </section>
          <Button
            kind="primary"
            icon="folder"
            id="diagnostic-save"
            busy={busy === "save"}
            onClick={() => void save()}
          >
            {t("diagnostic.save")}
          </Button>
        </>
      )}
      {asking && (
        <Confirm
          title={t("diagnostic.clear")}
          text={t("diagnostic.clear_text")}
          action={t("diagnostic.clear_action")}
          onConfirm={() => void clear()}
          onClose={() => setAsking(false)}
        />
      )}
    </Panel>
  );
}
