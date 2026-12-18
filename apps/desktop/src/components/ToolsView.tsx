import { useState } from "react";
import {
  Cpu,
  Download,
  FileArchive,
  Layers,
  Search,
} from "lucide-react";
import { formatBytes } from "../lib/format";
import type {
  HfModelFile,
  HfModelInfo,
  ZipPeekResult,
} from "../types";

export function ToolsView({
  onExpandBatch,
  onQueueBatch,
  onPeekZip,
  onAddZipDownload,
  onProbeHf,
  onQueueHfFiles,
}: {
  onExpandBatch: (pattern: string) => Promise<string[]>;
  onQueueBatch: (pattern: string) => Promise<number>;
  onPeekZip: (url: string) => Promise<ZipPeekResult>;
  onAddZipDownload: (url: string) => Promise<void>;
  onProbeHf: (repo: string, mirror?: string, token?: string) => Promise<HfModelInfo>;
  onQueueHfFiles: (files: HfModelFile[]) => Promise<number>;
}) {
  const [tab, setTab] = useState<"batch" | "zip" | "hf">("batch");
  const [feedback, setFeedback] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  // Hugging Face state
  const [hfRepo, setHfRepo] = useState("");
  const [hfMirror, setHfMirror] = useState("");
  const [hfToken, setHfToken] = useState("");
  const [hfLoading, setHfLoading] = useState(false);
  const [hfInfo, setHfInfo] = useState<HfModelInfo | null>(null);
  const [hfFilter, setHfFilter] = useState("");
  const [hfSelected, setHfSelected] = useState<Record<string, boolean>>({});

  // Batch generator state
  const [batchPattern, setBatchPattern] = useState("");
  const [batchPreview, setBatchPreview] = useState<string[]>([]);
  const [batchBusy, setBatchBusy] = useState(false);

  // ZIP peek state
  const [zipUrl, setZipUrl] = useState("");
  const [zipResult, setZipResult] = useState<ZipPeekResult | null>(null);
  const [zipBusy, setZipBusy] = useState(false);

  const extractErr = (e: unknown) =>
    typeof e === "object" && e && "message" in e
      ? String((e as { message: unknown }).message)
      : String(e);

  const handleProbeHf = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    setFeedback(null);
    setHfLoading(true);
    try {
      const info = await onProbeHf(
        hfRepo.trim(),
        hfMirror.trim() || undefined,
        hfToken.trim() || undefined
      );
      setHfInfo(info);
      const initial: Record<string, boolean> = {};
      info.files.forEach((f, idx) => {
        if (idx < 3 || f.isGguf) initial[f.path] = true;
      });
      setHfSelected(initial);
      setFeedback(`Found ${info.files.length} files in ${info.repoId}.`);
    } catch (err) {
      setError(extractErr(err));
    } finally {
      setHfLoading(false);
    }
  };

  const handleQueueHf = async () => {
    if (!hfInfo) return;
    const chosen = hfInfo.files.filter((f) => hfSelected[f.path]);
    if (chosen.length === 0) {
      setError("Select at least one file first.");
      return;
    }
    setError(null);
    try {
      const count = await onQueueHfFiles(chosen);
      setFeedback(`Added ${count} download(s).`);
    } catch (err) {
      setError(extractErr(err));
    }
  };

  const handlePreviewBatch = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    setFeedback(null);
    setBatchBusy(true);
    try {
      const urls = await onExpandBatch(batchPattern.trim());
      setBatchPreview(urls);
      setFeedback(`Generated ${urls.length} links.`);
    } catch (err) {
      setError(extractErr(err));
    } finally {
      setBatchBusy(false);
    }
  };

  const handleQueueBatch = async () => {
    setError(null);
    setBatchBusy(true);
    try {
      const count = await onQueueBatch(batchPattern.trim());
      setFeedback(`Added ${count} batch download(s).`);
    } catch (err) {
      setError(extractErr(err));
    } finally {
      setBatchBusy(false);
    }
  };

  const handlePeekZip = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    setFeedback(null);
    setZipBusy(true);
    try {
      const res = await onPeekZip(zipUrl.trim());
      setZipResult(res);
      setFeedback(
        `Archive contains ${res.entries.length} items (${formatBytes(res.totalArchiveBytes)}).`
      );
    } catch (err) {
      setError(extractErr(err));
    } finally {
      setZipBusy(false);
    }
  };

  const visibleHfFiles = (hfInfo?.files ?? []).filter((f) =>
    !hfFilter.trim()
      ? true
      : f.path.toLowerCase().includes(hfFilter.trim().toLowerCase())
  );

  return (
    <div className="space-y-5 text-xs">
      <div className="inline-flex flex-wrap gap-1.5 rounded-2xl border border-white/[0.06] bg-[#0D0D10] p-1.5">
        {[
          { id: "batch" as const, label: "Batch Links", icon: <Layers className="h-4 w-4" /> },
          { id: "zip" as const, label: "ZIP Archive Preview", icon: <FileArchive className="h-4 w-4" /> },
          { id: "hf" as const, label: "Hugging Face Models", icon: <Cpu className="h-4 w-4" /> },
        ].map((item) => (
          <button
            key={item.id}
            type="button"
            onClick={() => {
              setTab(item.id);
              setError(null);
              setFeedback(null);
            }}
            className={`inline-flex h-9 items-center justify-center gap-2 rounded-xl px-4 font-medium transition ${
              tab === item.id
                ? "bg-white text-[#09090B] shadow-[0_2px_12px_rgba(255,255,255,0.12)]"
                : "text-zinc-400 hover:bg-white/[0.05] hover:text-white"
            }`}
          >
            {item.icon}
            {item.label}
          </button>
        ))}
      </div>

      {error && (
        <div className="rounded-xl border border-rose-500/30 bg-rose-500/10 px-4 py-2.5 text-rose-200">
          {error}
        </div>
      )}
      {feedback && (
        <div className="rounded-xl border border-emerald-400/30 bg-emerald-500/10 px-4 py-2.5 text-emerald-200">
          {feedback}
        </div>
      )}

      {tab === "batch" && (
        <div className="av-card space-y-4 p-5 shadow-[0_12px_32px_rgba(0,0,0,0.3)]">
          <div className="flex items-center gap-3.5">
            <div className="av-icon-box h-10 w-10">
              <Layers className="h-5 w-5" />
            </div>
            <div>
              <h3 className="text-sm font-semibold text-white">
                Batch Link Sequence
              </h3>
              <p className="mt-0.5 text-zinc-400">
                Download numbered or lettered file sequences automatically using{" "}
                <code className="text-zinc-200">[001..020]</code> or{" "}
                <code className="text-zinc-200">[a..f]</code>.
              </p>
            </div>
          </div>
          <form onSubmit={handlePreviewBatch} className="flex flex-wrap gap-2.5">
            <input
              type="text"
              required
              placeholder="https://example.com/files/part-[001..010].zip"
              value={batchPattern}
              onChange={(e) => setBatchPattern(e.target.value)}
              className="min-w-[260px] flex-1 rounded-xl border border-white/[0.10] bg-[#09090C] px-3.5 py-2.5 font-mono text-zinc-100 outline-none focus:border-white/45"
            />
            <button
              type="submit"
              disabled={batchBusy}
              className="rounded-full border border-white/15 bg-[#17171D] px-4 py-2.5 font-medium text-zinc-200 transition hover:border-white/40 hover:text-white"
            >
              Preview
            </button>
            <button
              type="button"
              disabled={batchBusy || !batchPattern.trim()}
              onClick={() => void handleQueueBatch()}
              className="inline-flex items-center gap-1.5 rounded-full bg-white px-5 py-2.5 font-semibold text-[#09090B] transition hover:bg-zinc-200 disabled:opacity-50"
            >
              <Download className="h-3.5 w-3.5" />
              Download All
            </button>
          </form>

          {batchPreview.length > 0 && (
            <div className="max-h-60 overflow-y-auto rounded-xl border border-white/[0.07] bg-[#09090C] p-3 font-mono text-[11px] text-zinc-300">
              {batchPreview.map((u) => (
                <div key={u} className="truncate py-0.5">
                  {u}
                </div>
              ))}
            </div>
          )}
        </div>
      )}

      {tab === "zip" && (
        <div className="av-card space-y-4 p-5 shadow-[0_12px_32px_rgba(0,0,0,0.3)]">
          <div className="flex items-center gap-3.5">
            <div className="av-icon-box h-10 w-10">
              <FileArchive className="h-5 w-5" />
            </div>
            <div>
              <h3 className="text-sm font-semibold text-white">ZIP Contents Preview</h3>
              <p className="mt-0.5 text-zinc-400">
                Inspect files inside a remote `.zip` archive before downloading the full file.
              </p>
            </div>
          </div>
          <form onSubmit={handlePeekZip} className="flex flex-wrap gap-2.5">
            <input
              type="url"
              required
              placeholder="https://example.com/release.zip"
              value={zipUrl}
              onChange={(e) => setZipUrl(e.target.value)}
              className="min-w-[260px] flex-1 rounded-xl border border-white/[0.10] bg-[#09090C] px-3.5 py-2.5 text-zinc-100 outline-none focus:border-white/45"
            />
            <button
              type="submit"
              disabled={zipBusy}
              className="inline-flex items-center gap-1.5 rounded-full bg-white px-5 py-2.5 font-semibold text-[#09090B] transition hover:bg-zinc-200 disabled:opacity-50"
            >
              <Search className="h-3.5 w-3.5" />
              {zipBusy ? "Inspecting…" : "Preview ZIP"}
            </button>
          </form>

          {zipResult && (
            <div className="space-y-3 border-t border-white/[0.08] pt-3">
              <div className="flex items-center justify-between">
                <span className="text-zinc-400">
                  {zipResult.entries.length} items · Total{" "}
                  <strong className="text-white">
                    {formatBytes(zipResult.totalArchiveBytes)}
                  </strong>
                </span>
                <button
                  type="button"
                  onClick={() => void onAddZipDownload(zipResult.url)}
                  className="inline-flex items-center gap-1.5 rounded-full bg-white px-4 py-1.5 font-semibold text-[#09090B] transition hover:bg-zinc-200"
                >
                  <Download className="h-3.5 w-3.5" />
                  Download Archive
                </button>
              </div>
              <div className="max-h-64 overflow-y-auto rounded-xl border border-white/[0.07] bg-[#09090C] p-2">
                {zipResult.entries.map((entry) => (
                  <div
                    key={entry.name}
                    className="flex items-center justify-between gap-3 rounded px-2.5 py-1 font-mono text-[11px]"
                  >
                    <span className="truncate text-zinc-200">{entry.name}</span>
                    <span className="shrink-0 text-zinc-500">
                      {entry.isDir ? "Folder" : formatBytes(entry.uncompressedSize)}
                    </span>
                  </div>
                ))}
              </div>
            </div>
          )}
        </div>
      )}

      {tab === "hf" && (
        <div className="av-card space-y-4 p-5 shadow-[0_12px_32px_rgba(0,0,0,0.3)]">
          <div className="flex items-center gap-3.5">
            <div className="av-icon-box h-10 w-10">
              <Cpu className="h-5 w-5" />
            </div>
            <div>
              <h3 className="text-sm font-semibold text-white">
                Hugging Face Model Downloader
              </h3>
              <p className="mt-0.5 text-zinc-400">
                Browse model repositories and download selected weights at full multi-connection speed.
              </p>
            </div>
          </div>
          <form onSubmit={handleProbeHf} className="grid grid-cols-1 gap-3 sm:grid-cols-3">
            <input
              type="text"
              required
              placeholder="owner/model or repository URL"
              value={hfRepo}
              onChange={(e) => setHfRepo(e.target.value)}
              className="rounded-xl border border-white/[0.10] bg-[#09090C] px-3.5 py-2.5 text-zinc-100 outline-none focus:border-white/45 sm:col-span-2"
            />
            <input
              type="url"
              placeholder="Mirror URL (optional)"
              value={hfMirror}
              onChange={(e) => setHfMirror(e.target.value)}
              className="rounded-xl border border-white/[0.10] bg-[#09090C] px-3.5 py-2.5 text-zinc-100 outline-none focus:border-white/45"
            />
            <input
              type="password"
              placeholder="Access token (optional, for private/gated models)"
              value={hfToken}
              onChange={(e) => setHfToken(e.target.value)}
              className="rounded-xl border border-white/[0.10] bg-[#09090C] px-3.5 py-2.5 text-zinc-100 outline-none focus:border-white/45 sm:col-span-2"
            />
            <button
              type="submit"
              disabled={hfLoading}
              className="inline-flex items-center justify-center gap-1.5 rounded-full bg-white px-4 py-2.5 font-semibold text-[#09090B] transition hover:bg-zinc-200 disabled:opacity-50"
            >
              <Search className="h-3.5 w-3.5" />
              {hfLoading ? "Loading…" : "Browse Files"}
            </button>
          </form>

          {hfInfo && (
            <div className="space-y-3 border-t border-white/[0.08] pt-4">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <input
                  type="text"
                  placeholder="Filter files…"
                  value={hfFilter}
                  onChange={(e) => setHfFilter(e.target.value)}
                  className="w-64 rounded-xl border border-white/[0.10] bg-[#09090C] px-3 py-1.5 text-zinc-100 outline-none focus:border-white/45"
                />
                <button
                  type="button"
                  onClick={() => void handleQueueHf()}
                  className="inline-flex items-center gap-1.5 rounded-full bg-white px-4 py-1.5 font-semibold text-[#09090B] transition hover:bg-zinc-200"
                >
                  <Download className="h-3.5 w-3.5" />
                  Download Selected ({Object.values(hfSelected).filter(Boolean).length})
                </button>
              </div>
              <div className="max-h-72 space-y-1 overflow-y-auto rounded-xl border border-white/[0.07] bg-[#09090C] p-2">
                {visibleHfFiles.map((file) => (
                  <label
                    key={file.path}
                    className="flex cursor-pointer items-center justify-between gap-3 rounded-lg px-2.5 py-1.5 transition hover:bg-white/[0.04]"
                  >
                    <div className="flex min-w-0 items-center gap-2.5">
                      <input
                        type="checkbox"
                        checked={Boolean(hfSelected[file.path])}
                        onChange={(e) =>
                          setHfSelected((prev) => ({
                            ...prev,
                            [file.path]: e.target.checked,
                          }))
                        }
                        className="accent-white"
                      />
                      <span className="truncate font-mono text-zinc-200">{file.path}</span>
                    </div>
                    <span className="shrink-0 font-mono text-zinc-400">
                      {formatBytes(file.size)}
                    </span>
                  </label>
                ))}
              </div>
            </div>
          )}
        </div>
      )}
    </div>
  );
}
