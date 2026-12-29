import { useCallback, useEffect, useState } from "react";
import { call, errorMessage, on, pickFiles, pickSavePath } from "../lib/api";
import { formatBytes, formatDateTime, relativeTime } from "../lib/format";
import { Markdown } from "../lib/markdown";
import { useApp } from "../state/AppProvider";
import { Icon } from "../components/Icon";
import { Empty } from "../components/ui";
import { Modal } from "../components/Modal";
import type { Document, ImportReport, SearchHit } from "../lib/types";

export function KnowledgeView() {
  const { toast, openLink, reveal, bumpData, dataVersion, refreshCounts } = useApp();
  const [documents, setDocuments] = useState<Document[]>([]);
  const [hits, setHits] = useState<SearchHit[] | null>(null);
  const [query, setQuery] = useState("");
  const [importing, setImporting] = useState(false);
  const [progress, setProgress] = useState<{ done: number; total: number; current: string } | null>(null);
  const [summary, setSummary] = useState<{ doc: Document; text: string; method: string } | null>(null);
  const [summarising, setSummarising] = useState<string | null>(null);
  const [busyDoc, setBusyDoc] = useState<string | null>(null);
  const [deleteTarget, setDeleteTarget] = useState<Document | null>(null);
  const [ocrInfo, setOcrInfo] = useState<{ tesseract: boolean; pdftoppm: boolean } | null>(null);

  const load = useCallback(async () => {
    try {
      setDocuments(await call<Document[]>("knowledge_list"));
    } catch (error) {
      toast("error", errorMessage(error));
    }
  }, [toast]);

  useEffect(() => {
    void load();
  }, [load, dataVersion]);

  useEffect(() => {
    void call<{ tesseract: boolean; pdftoppm: boolean }>("ocr_availability")
      .then(setOcrInfo)
      .catch(() => setOcrInfo(null));
  }, []);

  useEffect(() => {
    let dispose: (() => void) | undefined;
    void on<{ done: number; total: number; current: string }>("knowledge:progress", (payload) => {
      setProgress(payload.done >= payload.total ? null : payload);
    }).then((unlisten) => {
      dispose = unlisten;
    });
    return () => dispose?.();
  }, []);

  const importFiles = async () => {
    const files = await pickFiles();
    if (!files.length) return;
    setImporting(true);
    setProgress({ done: 0, total: files.length, current: "" });
    try {
      const report = await call<ImportReport>("knowledge_import", { paths: files });
      const parts = [
        report.imported.length ? `${report.imported.length} imported` : null,
        report.ocred ? `${report.ocred} via OCR` : null,
        report.skipped.length ? `${report.skipped.length} already in the library` : null,
        report.failed.length ? `${report.failed.length} failed` : null,
      ].filter(Boolean);
      toast(report.failed.length ? "error" : "ok", parts.join(" · ") || "Nothing to import.");
      if (report.failed.length) {
        toast("error", report.failed[0]);
      }
      await load();
      await refreshCounts();
      bumpData();
    } catch (error) {
      toast("error", errorMessage(error));
    } finally {
      setImporting(false);
      setProgress(null);
    }
  };

  const search = async () => {
    if (!query.trim()) {
      setHits(null);
      return;
    }
    try {
      setHits(await call<SearchHit[]>("knowledge_search", { query: query.trim(), limit: 15 }));
    } catch (error) {
      toast("error", errorMessage(error));
    }
  };

  const reindex = async (doc: Document) => {
    setBusyDoc(doc.id);
    try {
      await call("knowledge_reindex", { id: doc.id });
      toast("ok", `Re-indexed “${doc.title}”.`);
      await load();
    } catch (error) {
      toast("error", errorMessage(error));
    } finally {
      setBusyDoc(null);
    }
  };

  const refreshEmbeddings = async (doc: Document) => {
    setBusyDoc(doc.id);
    try {
      const count = await call<number>("knowledge_refresh_embeddings", { id: doc.id });
      toast("ok", count ? `Embedded ${count} passage(s).` : "No embedding model configured.");
      await load();
    } catch (error) {
      toast("error", errorMessage(error));
    } finally {
      setBusyDoc(null);
    }
  };

  const refreshAll = async () => {
    setBusyDoc("all");
    try {
      const count = await call<number>("knowledge_refresh_all");
      toast("ok", count ? `Refreshed ${count} passage(s).` : "No embedding model configured.");
      await load();
    } catch (error) {
      toast("error", errorMessage(error));
    } finally {
      setBusyDoc(null);
    }
  };

  const summarise = async (doc: Document) => {
    setSummarising(doc.id);
    try {
      const result = await call<{ summary: string; method: string }>("knowledge_summarise", { id: doc.id });
      setSummary({ doc, text: result.summary, method: result.method });
    } catch (error) {
      toast("error", errorMessage(error));
    } finally {
      setSummarising(null);
    }
  };

  const exportDoc = async (doc: Document) => {
    const extension = doc.path.split(".").pop() ?? "txt";
    const path = await pickSavePath(`${doc.title}.${extension}`);
    if (!path) return;
    try {
      await call("knowledge_export", { id: doc.id, target: path });
      toast("ok", "Saved a copy.");
    } catch (error) {
      toast("error", errorMessage(error));
    }
  };

  const totalChunks = documents.reduce((sum, doc) => sum + doc.chunks, 0);
  const totalBytes = documents.reduce((sum, doc) => sum + doc.bytes, 0);
  const embedded = documents.filter((doc) => doc.embeddingModel).length;

  return (
    <div className="view knowledge">
      <section className="card pad">
        <div className="row between wrap" style={{ gap: 12 }}>
          <div>
            <div className="card-title"><Icon name="knowledge" size={16} /> Your local library</div>
            <p className="muted" style={{ fontSize: "0.83rem", marginTop: 5 }}>
              {documents.length} {documents.length === 1 ? "document" : "documents"} · {totalChunks} passages ·{' '}
              {formatBytes(totalBytes)} stored · {embedded} semantically indexed
            </p>
            {ocrInfo && (
              <p className="field-hint" style={{ marginTop: 4 }}>
                OCR: Tesseract {ocrInfo.tesseract ? "found" : "missing"} · Poppler{" "}
                {ocrInfo.pdftoppm ? "found" : "missing"} — enable it in Settings → Extensions.
              </p>
            )}
          </div>
          <div className="row">
            <button
              type="button"
              className="btn ghost"
              title="Re-embed every document"
              onClick={() => void refreshAll()}
              disabled={busyDoc === "all"}
            >
              {busyDoc === "all" ? <span className="spinner" /> : <Icon name="refresh" size={14} />}
              Refresh index
            </button>
            <button type="button" className="btn primary" onClick={() => void importFiles()} disabled={importing}>
              {importing ? <span className="spinner" /> : <Icon name="upload" size={15} />}
              {importing ? "Importing…" : "Import documents"}
            </button>
          </div>
        </div>
        {progress && (
          <div style={{ marginTop: 14 }}>
            <div className="row between" style={{ fontSize: "0.76rem", marginBottom: 5 }}>
              <span className="muted">{progress.current || "Reading files…"}</span>
              <span className="muted-2">{progress.done}/{progress.total}</span>
            </div>
            <div className="progress">
              <div className="progress-bar" style={{ width: `${progress.total ? (progress.done / progress.total) * 100 : 0}%` }} />
            </div>
          </div>
        )}
        <div className="research-row" style={{ marginTop: 14 }}>
          <span className="research-icon"><Icon name="search" size={17} /></span>
          <input
            className="research-input"
            placeholder="Search your documents (keyword + meaning)…"
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter") void search();
            }}
          />
          <button type="button" className="btn" onClick={() => void search()}>
            Search
          </button>
          {hits !== null && (
            <button type="button" className="btn ghost" onClick={() => { setHits(null); setQuery(""); }}>
              Clear
            </button>
          )}
        </div>
      </section>

      {hits !== null && (
        <section className="card">
          <div className="card-head">
            <span className="card-title"><Icon name="search" size={15} /> {hits.length} matching passages</span>
          </div>
          {hits.length === 0 ? (
            <div className="card-body">
              <p className="muted">No passages matched. Try different words, or import more documents.</p>
            </div>
          ) : (
            <div className="hit-list">
              {hits.map((hit) => (
                <div className="hit" key={hit.chunkId}>
                  <div className="row between">
                    <span className="hit-title">{hit.documentTitle}{hit.page ? ` · p.${hit.page}` : ""}</span>
                    <span className="badge">{hit.kind}</span>
                  </div>
                  <p className="hit-snippet">{hit.snippet}</p>
                </div>
              ))}
            </div>
          )}
        </section>
      )}

      <section className="card">
        <div className="card-head">
          <span className="card-title"><Icon name="document" size={16} /> Documents</span>
          <span className="chip">Local copies</span>
        </div>
        {documents.length === 0 ? (
          <div className="card-body">
            <Empty
              icon="knowledge"
              title="The library is empty"
              text="Import PDFs, Word documents, Markdown, CSV or plain text. Text is extracted on this machine, chunked and indexed. Nothing is uploaded."
              action={
                <button type="button" className="btn subtle" onClick={() => void importFiles()}>
                  <Icon name="upload" size={14} /> Import documents
                </button>
              }
            />
          </div>
        ) : (
          <div className="table-wrap" style={{ border: 0, borderRadius: 0 }}>
            <table className="table">
              <thead>
                <tr>
                  <th>Document</th>
                  <th>Type</th>
                  <th>Size</th>
                  <th>Passages</th>
                  <th>Added</th>
                  <th aria-label="Actions" />
                </tr>
              </thead>
              <tbody>
                {documents.map((doc) => (
                  <tr key={doc.id}>
                    <td>
                      <div className="row" style={{ gap: 9 }}>
                        <span className="doc-icon"><Icon name="file" size={14} /></span>
                        <div>
                          <div className="row-title">{doc.title}</div>
                          <div className="row-sub">
                            {doc.pages > 1 ? `${doc.pages} pages · ` : ""}
                            {doc.embeddingModel ? "semantic index" : "keyword index"}
                            {doc.sourcePath ? " · source tracked" : ""}
                          </div>
                          {doc.stale && (
                            <span className="badge stale-badge" style={{ marginTop: 4 }}>
                              original changed
                            </span>
                          )}
                        </div>
                      </div>
                    </td>
                    <td><span className="badge">{doc.kind}</span></td>
                    <td>{formatBytes(doc.bytes)}</td>
                    <td>{doc.chunks}</td>
                    <td title={formatDateTime(doc.addedAt)}>{relativeTime(doc.addedAt)}</td>
                    <td>
                      <div className="row" style={{ gap: 2, justifyContent: "flex-end" }}>
                        {doc.sourcePath && (
                          <button
                            type="button"
                            className="icon-btn"
                            title="Re-index from the original file"
                            onClick={() => void reindex(doc)}
                            disabled={busyDoc === doc.id}
                          >
                            {busyDoc === doc.id ? <span className="spinner" /> : <Icon name="refresh" size={14} />}
                          </button>
                        )}
                        <button
                          type="button"
                          className="icon-btn"
                          title="Refresh embeddings"
                          onClick={() => void refreshEmbeddings(doc)}
                          disabled={busyDoc === doc.id}
                        >
                          <Icon name="zap" size={14} />
                        </button>
                        <button
                          type="button"
                          className="icon-btn"
                          title="Summarise"
                          onClick={() => void summarise(doc)}
                          disabled={summarising === doc.id}
                        >
                          {summarising === doc.id ? <span className="spinner" /> : <Icon name="sparkle" size={14} />}
                        </button>
                        <button type="button" className="icon-btn" title="Save a copy" onClick={() => void exportDoc(doc)}>
                          <Icon name="download" size={14} />
                        </button>
                        <button type="button" className="icon-btn" title="Show in folder" onClick={() => void reveal(doc.path)}>
                          <Icon name="folder" size={14} />
                        </button>
                        <button type="button" className="icon-btn danger" title="Delete" onClick={() => setDeleteTarget(doc)}>
                          <Icon name="trash" size={14} />
                        </button>
                      </div>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </section>

      {summary && (
        <Modal
          title={summary.doc.title}
          subtitle={`Summary method: ${summary.method}`}
          onClose={() => setSummary(null)}
          wide
          footer={
            <>
              <button
                type="button"
                className="btn ghost"
                onClick={async () => {
                  await navigator.clipboard.writeText(summary.text).catch(() => undefined);
                  toast("ok", "Summary copied.");
                }}
              >
                <Icon name="copy" size={14} /> Copy
              </button>
              <button type="button" className="btn" onClick={() => setSummary(null)}>Close</button>
            </>
          }
        >
          <Markdown text={summary.text} onOpenLink={openLink} />
        </Modal>
      )}

      {deleteTarget && (
        <Modal
          title="Delete from the library?"
          onClose={() => setDeleteTarget(null)}
          footer={
            <>
              <button type="button" className="btn ghost" onClick={() => setDeleteTarget(null)}>Keep it</button>
              <button
                type="button"
                className="btn danger"
                onClick={async () => {
                  try {
                    await call("knowledge_delete", { id: deleteTarget.id });
                    setDeleteTarget(null);
                    await load();
                    await refreshCounts();
                    bumpData();
                    toast("ok", "Document and its stored copy removed.");
                  } catch (error) {
                    toast("error", errorMessage(error));
                  }
                }}
              >
                Delete permanently
              </button>
            </>
          }
        >
          <p className="muted" style={{ fontSize: "0.86rem" }}>
            This removes “{deleteTarget.title}”, its {deleteTarget.chunks} passages, the search index entries and the
            stored copy inside NovaMind. Your original file is not touched.
          </p>
        </Modal>
      )}
    </div>
  );
}
