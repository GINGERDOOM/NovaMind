import { useCallback, useEffect, useState } from "react";
import { call, errorMessage, on } from "../lib/api";
import { formatDateTime, sourceKindLabel } from "../lib/format";
import { Markdown } from "../lib/markdown";
import { useApp } from "../state/AppProvider";
import { Icon } from "../components/Icon";
import { Empty, Spinner } from "../components/ui";
import { Modal } from "../components/Modal";
import type { ResearchResult, SavedResearch, SourceRef } from "../lib/types";

const providerLabel: Record<string, string> = {
  auto: "Automatic (DuckDuckGo → Searx → Wikipedia)",
  duckduckgo: "DuckDuckGo",
  searx: "Searx instance",
  wikipedia: "Wikipedia",
};

function SourceCard({ source, index, onOpen }: { source: SourceRef; index: number; onOpen: (url: string) => void }) {
  return (
    <div className="source-card">
      <div className="row between">
        <span className="source-index">{index}</span>
        <span className={`badge ${source.kind}`}>{sourceKindLabel(source.kind)}</span>
      </div>
      <div className="source-card-title">{source.title}</div>
      <div className="source-card-meta">
        <span>{source.publisher}</span>
        {source.published && <span>· {source.published}</span>}
      </div>
      <div className="row" style={{ marginTop: 8, gap: 6 }}>
        <button type="button" className="btn sm ghost" onClick={() => onOpen(source.url)}>
          <Icon name="external" size={13} /> Open
        </button>
        <button
          type="button"
          className="btn sm ghost"
          onClick={async () => {
            await navigator.clipboard.writeText(source.url).catch(() => undefined);
          }}
          title="Copy link"
        >
          <Icon name="copy" size={13} />
        </button>
      </div>
    </div>
  );
}

export function ResearchView() {
  const { settings, saveSettings, toast, openLink, dataVersion } = useApp();
  const [query, setQuery] = useState("");
  const [running, setRunning] = useState(false);
  const [progress, setProgress] = useState("");
  const [result, setResult] = useState<ResearchResult | null>(null);
  const [saved, setSaved] = useState<SavedResearch[]>([]);
  const [openSaved, setOpenSaved] = useState<SavedResearch | null>(null);

  const loadSaved = useCallback(async () => {
    try {
      setSaved(await call<SavedResearch[]>("research_list"));
    } catch {
      /* non-critical */
    }
  }, []);

  useEffect(() => {
    void loadSaved();
  }, [loadSaved, dataVersion]);

  useEffect(() => {
    let dispose: (() => void) | undefined;
    void on<{ stage: string; message: string }>("research:progress", (payload) => {
      setProgress(payload.message);
    }).then((unlisten) => {
      dispose = unlisten;
    });
    return () => dispose?.();
  }, []);

  const run = async () => {
    if (!query.trim() || running) return;
    if (!settings.allowNetwork) {
      toast("error", "Turn on network access in Settings → Privacy before researching the web.");
      return;
    }
    setRunning(true);
    setResult(null);
    setProgress("Starting…");
    try {
      const data = await call<ResearchResult>("research_run", { question: query.trim() });
      setResult(data);
      if (data.notes.length) {
        /* notes are rendered with the answer */
      }
    } catch (error) {
      toast("error", errorMessage(error));
    } finally {
      setRunning(false);
      setProgress("");
    }
  };

  const save = async () => {
    if (!result) return;
    try {
      await call("research_save", { result });
      await loadSaved();
      toast("ok", "Saved to your research library.");
    } catch (error) {
      toast("error", errorMessage(error));
    }
  };

  return (
    <div className="view research">
      <section className="card pad research-bar">
        <div className="research-row">
          <span className="research-icon"><Icon name="research" size={18} /></span>
          <input
            className="research-input"
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter") void run();
            }}
            placeholder="Ask a question you want sourced answers for…"
            aria-label="Research question"
          />
          <button type="button" className="btn primary" onClick={() => void run()} disabled={running || !query.trim()}>
            {running ? <span className="spinner" /> : <Icon name="search" size={15} />}
            {running ? "Researching" : "Research"}
          </button>
        </div>
        <div className="research-options">
          <label className="inline-field">
            <span>Sources to read</span>
            <select
              className="select sm"
              value={settings.researchSources}
              onChange={(event) => void saveSettings({ researchSources: Number(event.target.value) })}
            >
              {[2, 3, 4, 5, 6, 8].map((value) => (
                <option key={value} value={value}>{value}</option>
              ))}
            </select>
          </label>
          <span className="dot-sep" />
          <span className="muted" style={{ fontSize: "0.77rem" }}>
            {providerLabel[settings.searchProvider] ?? settings.searchProvider}
          </span>
          <span className="dot-sep" />
          <span className={`chip ${settings.allowNetwork ? "warn" : "ok"}`} style={{ height: 22 }}>
            <span className="dot" />
            {settings.allowNetwork ? "network on" : "network off"}
          </span>
          {!settings.allowNetwork && (
            <button type="button" className="link-btn" onClick={() => void saveSettings({ allowNetwork: true })}>
              Allow network access
            </button>
          )}
        </div>
      </section>

      {running && (
        <section className="card pad row" style={{ gap: 14 }}>
          <Spinner />
          <div className="grow">
            <div style={{ fontWeight: 600, fontSize: "0.88rem" }}>{progress || "Searching…"}</div>
            <p className="muted" style={{ fontSize: "0.78rem", marginTop: 3 }}>
              Pages are fetched with private-network blocking, size limits and a 20 second timeout. Only fetched pages
              can be cited.
            </p>
          </div>
        </section>
      )}

      {result && (
        <article className="card research-result">
          <div className="card-head">
            <span className="card-title"><Icon name="sparkle" size={16} /> {result.question}</span>
            <div className="card-actions">
              <span className="chip" title="How the answer was produced">{result.generatedBy}</span>
              <button type="button" className="btn sm" onClick={() => void save()}>
                <Icon name="download" size={13} /> Save
              </button>
            </div>
          </div>
          <div className="card-body stack" style={{ gap: 14 }}>
            <Markdown text={result.answer} onOpenLink={openLink} />
            {result.notes.length > 0 && (
              <div className="research-notes">
                <div className="row" style={{ gap: 6, fontWeight: 600, fontSize: "0.8rem" }}>
                  <Icon name="alert" size={13} /> What to keep in mind
                </div>
                <ul>
                  {result.notes.map((note, index) => (
                    <li key={index}>{note}</li>
                  ))}
                </ul>
              </div>
            )}
            <div className="row between muted-2" style={{ fontSize: "0.75rem" }}>
              <span>{result.sources.length} sources fetched at {formatDateTime(result.searchedAt)}</span>
              <span>{Math.round(result.elapsedMs / 100) / 10}s</span>
            </div>
          </div>
          <div className="source-grid">
            {result.sources.map((source, index) => (
              <SourceCard key={`${source.url}-${index}`} source={source} index={index + 1} onOpen={openLink} />
            ))}
          </div>
        </article>
      )}

      <section className="card">
        <div className="card-head">
          <span className="card-title"><Icon name="knowledge" size={16} /> Saved research</span>
          <span className="chip">{saved.length}</span>
        </div>
        {saved.length === 0 ? (
          <div className="card-body">
            <Empty
              icon="research"
              title="Nothing saved yet"
              text="Research answers you save are stored locally with their sources, so you can revisit them offline."
            />
          </div>
        ) : (
          <div className="list">
            {saved.map((item) => (
              <div key={item.id} className="list-row">
                <span className="row-main">
                  <button type="button" className="link-btn" style={{ textAlign: "left" }} onClick={() => setOpenSaved(item)}>
                    {item.question}
                  </button>
                  <span className="row-sub">
                    {item.sources.length} sources · saved {formatDateTime(item.createdAt)}
                  </span>
                </span>
                <button
                  type="button"
                  className="icon-btn danger"
                  title="Delete"
                  onClick={async () => {
                    await call("research_delete", { id: item.id }).catch(() => undefined);
                    await loadSaved();
                  }}
                >
                  <Icon name="trash" size={14} />
                </button>
              </div>
            ))}
          </div>
        )}
      </section>

      {openSaved && (
        <Modal
          title={openSaved.question}
          subtitle={`Saved ${formatDateTime(openSaved.createdAt)}`}
          onClose={() => setOpenSaved(null)}
          wide
          footer={
            <button type="button" className="btn" onClick={() => setOpenSaved(null)}>Close</button>
          }
        >
          <Markdown text={openSaved.answer} onOpenLink={openLink} />
          <div className="source-grid" style={{ padding: 0 }}>
            {openSaved.sources.map((source, index) => (
              <SourceCard key={index} source={source} index={index + 1} onOpen={openLink} />
            ))}
          </div>
        </Modal>
      )}
    </div>
  );
}
