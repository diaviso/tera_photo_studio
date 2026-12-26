/** Extensions déclaratives et serveurs d'outils. Aucune ne reçoit de droit d'elle-même. */

import type {
  Adjustments,
  Extension,
  ExtensionReport,
  McpServer,
  McpTool,
} from "@teraphoto/contracts";
import { useState } from "react";
import { call } from "../api.ts";
import { useText } from "../i18n.ts";
import { Icon } from "../icons.tsx";
import { goSettings } from "../nav.ts";
import { fail, toast } from "../notices.ts";
import { copied } from "../retouch/session.ts";
import { services } from "../services.ts";
import { useStore, value } from "../store.ts";
import { Button, Confirm, Dialog, Field, Panel, Toggle, useReply } from "../ui.tsx";

/** Change quand une liste est à relire. */
const at = value(0);
const again = () => at.update((n) => n + 1);

async function pick(): Promise<string | null> {
  const { grants } = await call("picker.open", { purpose: "extension", multiple: false });
  return grants[0]?.grantId ?? null;
}

/** Tout ce que contient le fichier, avant de dire oui. Rien n'est encore installé. */
function Install(props: { grantId: string; report: ExtensionReport; onClose: () => void }) {
  const t = useText();
  const [busy, setBusy] = useState(false);
  const { manifest: m, installedVersion, sha256 } = props.report;
  const install = async () => {
    setBusy(true);
    try {
      await call("extension.install", { grantId: props.grantId, sha256 });
      again();
      toast(t("extension.installed", { name: m.name }), "good");
      props.onClose();
    } catch (e) {
      fail(e);
    } finally {
      setBusy(false);
    }
  };
  return (
    <Dialog title={m.name} onClose={props.onClose}>
      {m.description && <p>{m.description}</p>}
      <dl className="facts">
        <dt>{t("extension.author")}</dt>
        <dd>{m.author}</dd>
        <dt>{t("extension.license")}</dt>
        <dd>{m.license}</dd>
        <dt>{t("extension.version")}</dt>
        <dd>
          {installedVersion == null
            ? m.version
            : t("extension.replaces", { new: m.version, old: installedVersion })}
        </dd>
        <dt>{t("extension.print")}</dt>
        <dd className="chosen-text">{sha256}</dd>
      </dl>
      <ul className="notes">
        {m.parts.map((p) => (
          <li key={p.path}>
            {t(`extension.kind_${p.kind}`)} · {p.path} · {t.bytes(p.sizeBytes)}
          </li>
        ))}
      </ul>
      <p className="note">{t("extension.unproven")}</p>
      <div className="row end">
        <Button onClick={props.onClose}>{t("dialog.cancel")}</Button>
        <Button
          kind="primary"
          icon="import"
          id="extension-install"
          busy={busy}
          onClick={() => void install()}
        >
          {t("extension.install")}
        </Button>
      </div>
    </Dialog>
  );
}

function Installed({ e }: { e: Extension }) {
  const t = useText();
  const [leaving, setLeaving] = useState(false);
  const run = async (work: () => Promise<unknown>) => {
    try {
      await work();
      again();
    } catch (problem) {
      fail(problem);
    }
  };
  const { extensionId } = e;
  return (
    <li className="model" data-extension={extensionId}>
      <span className="badge-icon">
        <Icon name="album" />
      </span>
      <div className="stack">
        <p className="verdict">
          <strong>{e.name}</strong>
          <span className="pill">{t("extension.number", { n: e.version })}</span>
        </p>
        {e.description && <p className="note">{e.description}</p>}
        <p className="note">
          {e.author} · {e.license} ·{" "}
          {t("extension.inside", { styles: e.styles, flows: e.workflows, tables: e.tables })}
        </p>
        <Toggle
          label={t("extension.active")}
          checked={!e.disabled}
          onChange={(on) =>
            void run(() => call("extension.disable", { extensionId, disabled: !on }))
          }
        />
        <div className="row">
          <Button kind="quiet" icon="trash" onClick={() => setLeaving(true)}>
            {t("extension.remove")}
          </Button>
        </div>
      </div>
      {leaving && (
        <Confirm
          title={t("extension.remove_title", { name: e.name })}
          text={t("extension.remove_text")}
          action={t("extension.remove")}
          onConfirm={() => void run(() => call("extension.remove", { extensionId }))}
          onClose={() => setLeaving(false)}
        />
      )}
    </li>
  );
}

/** Un outil, dans les mots du serveur. Rien de ce qu'il écrit n'est suivi. */
function Tool({ server, tool }: { server: McpServer; tool: McpTool }) {
  const t = useText();
  const [typed, setTyped] = useState("{}");
  const [callId, setCallId] = useState<string | null>(null);
  const [found, setFound] = useState<{ settings: Adjustments; comment: string | null } | null>(
    null,
  );
  const ask = async () => {
    const id = crypto.randomUUID();
    setCallId(id);
    setFound(null);
    try {
      // Windows montre les arguments exacts et demande l'accord.
      const got = await call("mcp.call", {
        callId: id,
        serverId: server.serverId,
        toolId: tool.toolId,
        definitionSha256: tool.definitionSha256,
        arguments: typed,
      });
      if (got.suggestion) setFound({ settings: got.suggestion, comment: got.comment ?? null });
    } catch (e) {
      fail(e);
    } finally {
      setCallId(null);
    }
  };
  const stop = () => {
    if (callId) call("mcp.cancel", { callId }).catch(fail);
  };
  const keep = (settings: Adjustments) => {
    copied.set({ adjustments: settings });
    toast(t("mcp.copied"), "good");
  };
  return (
    <details data-tool={tool.toolId}>
      <summary>{tool.toolId}</summary>
      <p className="note">{t("mcp.their_words")}</p>
      <blockquote>
        <p>{tool.title}</p>
        {tool.description && <p className="chosen-text">{tool.description}</p>}
      </blockquote>
      <details>
        <summary>{t("mcp.schema")}</summary>
        <pre className="license">{tool.argumentsSchema}</pre>
      </details>
      {tool.refusedKey ? (
        <p className="note warning">{t.message(tool.refusedKey)}</p>
      ) : (
        <>
          <Field label={t("mcp.arguments")}>
            {(id) => (
              <textarea
                id={id}
                className="input"
                rows={4}
                maxLength={1000}
                spellCheck={false}
                value={typed}
                onChange={(e) => setTyped(e.target.value)}
              />
            )}
          </Field>
          <div className="row">
            <Button busy={callId !== null} onClick={() => void ask()}>
              {t("mcp.call")}
            </Button>
            {callId && (
              <Button kind="quiet" onClick={stop}>
                {t("dialog.cancel")}
              </Button>
            )}
          </div>
        </>
      )}
      {found && (
        <div className="stack" aria-live="polite" data-id="mcp-suggestion">
          <p>{t("mcp.suggestion")}</p>
          {found.comment && <blockquote className="chosen-text">{found.comment}</blockquote>}
          <ul className="notes">
            {Object.entries(found.settings).map(([name, v]) => (
              <li key={name}>
                {t.setting(`recipe.${name}`)}
                {typeof v === "number" && ` : ${v.toLocaleString(t.language)}`}
              </li>
            ))}
          </ul>
          <div className="row">
            <Button icon="copy" onClick={() => keep(found.settings)}>
              {t("mcp.keep")}
            </Button>
          </div>
        </div>
      )}
    </details>
  );
}

function Server({ s }: { s: McpServer }) {
  const t = useText();
  const [tools, setTools] = useState<{ list: McpTool[]; more: boolean } | null>(null);
  const [busy, setBusy] = useState(false);
  const [leaving, setLeaving] = useState(false);
  const look = async () => {
    setBusy(true);
    try {
      const { tools: list, more } = await call("mcp.discover", { serverId: s.serverId });
      setTools({ list, more });
    } catch (e) {
      fail(e);
    } finally {
      setBusy(false);
    }
  };
  const remove = () => call("mcp.unregister", { serverId: s.serverId }).then(again).catch(fail);
  return (
    <li className="stack" data-server={s.serverId}>
      <p className="verdict">
        <strong>{s.name}</strong>
        <span className="note">{s.address}</span>
      </p>
      <div className="row wrap">
        <Button busy={busy} onClick={() => void look()}>
          {t("mcp.discover")}
        </Button>
        <Button kind="quiet" icon="trash" onClick={() => setLeaving(true)}>
          {t("mcp.remove")}
        </Button>
      </div>
      {tools?.list.length === 0 && <p className="note">{t("mcp.no_tool")}</p>}
      {tools?.list.map((tool) => (
        <Tool key={tool.toolId + tool.definitionSha256} server={s} tool={tool} />
      ))}
      {tools?.more && <p className="note">{t("mcp.more")}</p>}
      {leaving && (
        <Confirm
          title={t("mcp.remove_title", { name: s.name })}
          text={t("mcp.remove_text")}
          action={t("mcp.remove")}
          onConfirm={() => void remove()}
          onClose={() => setLeaving(false)}
        />
      )}
    </li>
  );
}

function Servers() {
  const t = useText();
  const localOnly = useStore(services)?.localOnly ?? true;
  const list = useReply(`servers-${useStore(at)}`, () => call("mcp.list", {}));
  const [name, setName] = useState("");
  const [url, setUrl] = useState("");
  const [withToken, setWithToken] = useState(false);
  const [busy, setBusy] = useState(false);
  const add = async () => {
    setBusy(true);
    try {
      const transport = { kind: "http", url: url.trim() } as const;
      const { server } = await call("mcp.register", { name: name.trim(), transport, withToken });
      if (server) {
        setName("");
        setUrl("");
        again();
      }
    } catch (e) {
      fail(e);
    } finally {
      setBusy(false);
    }
  };
  return (
    <Panel title={t("mcp.title")} id="mcp" icon="flows">
      <p className="note">{t("mcp.text")}</p>
      <ul className="models-list">
        {list.data?.items.map((s) => (
          <Server key={s.serverId} s={s} />
        ))}
      </ul>
      {localOnly ? (
        <div className="row wrap">
          <p className="note">{t("mcp.closed")}</p>
          <Button id="mcp-open" onClick={() => goSettings("services")}>
            {t("outside.see")}
          </Button>
        </div>
      ) : (
        <>
          <Field label={t("mcp.name")}>
            {(id) => (
              <input
                id={id}
                className="input"
                maxLength={120}
                value={name}
                onChange={(e) => setName(e.target.value)}
              />
            )}
          </Field>
          <Field label={t("mcp.address")}>
            {(id) => (
              <input
                id={id}
                className="input"
                inputMode="url"
                spellCheck={false}
                placeholder="https://"
                maxLength={200}
                value={url}
                onChange={(e) => setUrl(e.target.value)}
              />
            )}
          </Field>
          <Toggle
            label={t("mcp.with_token")}
            note={t("mcp.token_text")}
            checked={withToken}
            onChange={setWithToken}
          />
          <div className="row">
            <Button
              id="mcp-add"
              icon="plus"
              busy={busy}
              disabled={!name.trim() || !/^https:\/\/[^\s/]+\.[^\s]+$/.test(url.trim())}
              onClick={() => void add()}
            >
              {t("mcp.add")}
            </Button>
          </div>
          <p className="note">{t("mcp.stdio_refused")}</p>
        </>
      )}
    </Panel>
  );
}

export function Extensions() {
  const t = useText();
  const list = useReply(`extensions-${useStore(at)}`, () => call("extension.list", {}));
  const [asked, setAsked] = useState<{ grantId: string; report: ExtensionReport } | null>(null);
  const [busy, setBusy] = useState(false);
  const add = async () => {
    setBusy(true);
    try {
      const grantId = await pick();
      if (grantId) {
        setAsked({ grantId, report: await call("extension.inspect", { grantId }) });
      }
    } catch (e) {
      fail(e);
    } finally {
      setBusy(false);
    }
  };
  return (
    <>
      <Panel title={t("extension.title")} id="extensions" icon="album">
        <p className="note">{t("extension.text")}</p>
        {list.data?.items.length === 0 && <p className="note">{t("extension.none")}</p>}
        <ul className="models-list">
          {list.data?.items.map((e) => (
            <Installed key={e.extensionId} e={e} />
          ))}
        </ul>
        <div className="row">
          <Button icon="import" id="extension-add" busy={busy} onClick={() => void add()}>
            {t("extension.add")}
          </Button>
        </div>
      </Panel>
      <Servers />
      {asked && <Install {...asked} onClose={() => setAsked(null)} />}
    </>
  );
}
