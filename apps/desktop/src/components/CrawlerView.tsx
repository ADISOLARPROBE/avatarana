import { useEffect, useMemo, useState } from "react";
import {
  CheckSquare,
  Download,
  Globe,
  Search,
  Square,
  Trash2,
} from "lucide-react";
import type { CrawlDetail, CrawlJob, StartCrawlRequest } from "../types";

type FilePreset = "all" | "media" | "docs" | "archives" | "images" | "custom";

const PRESETS: Record<FilePreset, { label: string; exts: string }> = {
  all: { label: "All Files", exts: "" },
  media: { label: "Video & Audio", exts: "mp4, mkv, webm, mov, mp3, flac, m4a, wav" },
  docs: { label: "Documents", exts: "pdf, doc, docx, xls, xlsx, ppt, pptx, epub, csv" },
  archives: { label: "Archives & Apps", exts: "zip, 7z, rar, tar, gz, iso, exe, msi, dmg, apk" },
  images: { label: "Images", exts: "png, jpg, jpeg, webp, gif, svg, avif" },
  custom: { label: "Custom", exts: "" },
};

function extractFileName(rawUrl: string): string {
  try {
    const u = new URL(rawUrl);
    const seg = u.pathname.split("/").filter(Boolean).pop();
    if (seg) return decodeURIComponent(seg);
    return u.hostname;
  } catch {
    return rawUrl;
  }
}

function extractExtBadge(rawUrl: string): string {
  const name = extractFileName(rawUrl);
  const dot = name.lastIndexOf(".");
  if (dot > 0 && dot < name.length - 1) {
    const ext = name.slice(dot + 1).toUpperCase();
    if (ext.length <= 6) return ext;
  }
  return "FILE";
}

export function CrawlerView({
  jobs,
  activeDetail,
  onStartCrawl,
  onSelectJob,
  onQueueSelected,
  onDeleteJob,
  onClearJobs,
}: {
  jobs: CrawlJob[];
  activeDetail: CrawlDetail | null;
  onStartCrawl: (req: StartCrawlRequest) => Promise<void>;
  onSelectJob: (jobId: string) => Promise<void>;
  onQueueSelected: (jobId: string, urlIds: string[]) => Promise<void>;
  onDeleteJob: (jobId: string) => Promise<void>;
  onClearJobs: () => Promise<void>;
}) {
  const [rootUrl, setRootUrl] = useState("");
  const [preset, setPreset] = useState<FilePreset>("all");
  const [customExts, setCustomExts] = useState("");
  const [maxDepth, setMaxDepth] = useState(1);
  const [maxPages, setMaxPages] = useState(25);
  const [respectRobots, setRespectRobots] = useState(false);
  const [running, setRunning] = useState(false);
  const [queueing, setQueueing] = useState(false);
  const [filterText, setFilterText] = useState("");
  const [selectedIds, setSelectedIds] = useState<Record<string, boolean>>({});
  const [error, setError] = useState<string | null>(null);

  const resourceUrls = useMemo(
    () => (activeDetail?.urls ?? []).filter((u) => u.kind === "resource"),
    [activeDetail]
  );

  useEffect(() => {
    const next: Record<string, boolean> = {};
    for (const item of resourceUrls) {
      if (!item.queuedDownloadId) {
        next[item.id] = true;
      }
    }
    setSelectedIds(next);
  }, [activeDetail?.job.id, resourceUrls]);

  const filteredResources = useMemo(() => {
    const q = filterText.trim().toLowerCase();
    if (!q) return resourceUrls;
    return resourceUrls.filter((u) => u.rawUrl.toLowerCase().includes(q));
  }, [resourceUrls, filterText]);

  const selectedCount = useMemo(
    () => filteredResources.filter((u) => selectedIds[u.id]).length,
    [filteredResources, selectedIds]
  );

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!rootUrl.trim()) return;
    setError(null);
    setRunning(true);
    try {
      const extSource = preset === "custom" ? customExts : PRESETS[preset].exts;
      const parsedExts = extSource
        .split(",")
        .map((s) => s.trim().replace(/^\./, ""))
        .filter(Boolean);

      await onStartCrawl({
        rootUrl: rootUrl.trim(),
        maxDepth,
        maxPages,
        extensions: parsedExts.length > 0 ? parsedExts : undefined,
        respectRobots,
      });
      setRootUrl("");
    } catch (err: unknown) {
      setError(
        typeof err === "object" && err && "message" in err
          ? String((err as { message: unknown }).message)
          : String(err)
      );
    } finally {
      setRunning(false);
    }
  };

  const toggleAllFiltered = () => {
    const allSelected =
      filteredResources.length > 0 &&
      filteredResources.every((u) => selectedIds[u.id]);
    const next = { ...selectedIds };
    for (const u of filteredResources) {
      next[u.id] = !allSelected;
    }
    setSelectedIds(next);
  };

  const handleDownloadSelected = async () => {
    if (!activeDetail) return;
    const ids = filteredResources
      .filter((u) => selectedIds[u.id])
      .map((u) => u.id);
    if (ids.length === 0) return;
    setQueueing(true);
    setError(null);
    try {
      await onQueueSelected(activeDetail.job.id, ids);
    } catch (err: unknown) {
      setError(
        typeof err === "object" && err && "message" in err
          ? String((err as { message: unknown }).message)
          : String(err)
      );
    } finally {
      setQueueing(false);
    }
  };

  return (
    <div className="space-y-5 text-xs">
      <form
        onSubmit={handleSubmit}
        className="av-card space-y-4 p-5 shadow-[0_12px_32px_rgba(0,0,0,0.3)]"
      >
        <div className="flex items-center gap-3.5">
          <div className="av-icon-box h-10 w-10">
            <Globe className="h-5 w-5" />
          </div>
          <div>
            <h2 className="text-sm font-semibold text-white">Website File Grabber</h2>
            <p className="mt-0.5 text-zinc-400">
              Scan any webpage to discover downloadable documents, media, archives, and installers.
            </p>
          </div>
        </div>

        {error && (
          <div className="rounded-xl border border-rose-500/30 bg-rose-500/10 px-3.5 py-2.5 text-rose-200">
            {error}
          </div>
        )}

        <div className="flex flex-wrap gap-2.5">
          <div className="relative min-w-[260px] flex-1">
            <Globe className="pointer-events-none absolute left-3.5 top-1/2 h-4 w-4 -translate-y-1/2 text-zinc-500" />
            <input
              type="url"
              required
              placeholder="https://example.com/downloads"
              value={rootUrl}
              onChange={(e) => setRootUrl(e.target.value)}
              className="av-input h-10 w-full pl-10 pr-3"
            />
          </div>

          <select
            value={maxDepth}
            onChange={(e) => setMaxDepth(Number(e.target.value))}
            className="av-input h-10 px-3 text-zinc-200"
            title="Link depth"
          >
            <option value={0}>This page only</option>
            <option value={1}>Follow links (1 level)</option>
            <option value={2}>Deep scan (2 levels)</option>
            <option value={3}>Deep scan (3 levels)</option>
          </select>

          <button
            type="submit"
            disabled={running}
            className="av-btn-primary h-10 px-5 text-xs shadow-[0_2px_16px_rgba(255,255,255,0.12)]"
          >
            <Search className="h-4 w-4" />
            {running ? "Scanning…" : "Scan Page"}
          </button>
        </div>

        <div className="flex flex-wrap items-center justify-between gap-3 pt-0.5">
          <div className="flex flex-wrap items-center gap-1.5">
            {(Object.keys(PRESETS) as FilePreset[]).map((key) => (
              <button
                key={key}
                type="button"
                onClick={() => setPreset(key)}
                className={`rounded-full border px-3 py-1 text-[11px] font-medium transition ${
                  preset === key
                    ? "border-white bg-white text-[#09090B]"
                    : "border-white/[0.10] bg-[#09090C] text-zinc-400 hover:border-white/30 hover:text-white"
                }`}
              >
                {PRESETS[key].label}
              </button>
            ))}
          </div>

          <div className="flex flex-wrap items-center gap-4 text-[11px] text-zinc-400">
            <label className="flex items-center gap-1.5">
              Page limit
              <input
                type="number"
                min={1}
                max={200}
                value={maxPages}
                onChange={(e) => setMaxPages(Math.max(1, Number(e.target.value) || 1))}
                className="w-16 rounded-lg border border-white/[0.10] bg-[#09090C] px-2 py-1 text-zinc-200 outline-none focus:border-white/40"
              />
            </label>
            <label className="flex cursor-pointer items-center gap-1.5">
              <input
                type="checkbox"
                checked={respectRobots}
                onChange={(e) => setRespectRobots(e.target.checked)}
                className="accent-white"
              />
              <span>Respect robots.txt</span>
            </label>
          </div>
        </div>

        {preset === "custom" && (
          <input
            type="text"
            placeholder="Enter extensions separated by commas (e.g. pdf, zip, mp4)"
            value={customExts}
            onChange={(e) => setCustomExts(e.target.value)}
            className="w-full rounded-xl border border-white/[0.10] bg-[#09090C] px-3.5 py-2 text-zinc-100 outline-none focus:border-white/45"
          />
        )}
      </form>

      <div className="grid grid-cols-1 gap-4 lg:grid-cols-12">
        {/* Recent Scans List */}
        <div className="av-card space-y-2.5 p-4 lg:col-span-4">
          <div className="flex items-center justify-between">
            <h3 className="font-semibold text-white">Scans</h3>
            {jobs.length > 0 && (
              <button
                type="button"
                onClick={() => void onClearJobs()}
                className="text-[11px] text-zinc-400 transition hover:text-rose-300"
              >
                Clear all
              </button>
            )}
          </div>

          {jobs.length === 0 ? (
            <p className="py-10 text-center text-zinc-500">
              Enter a webpage URL above to find downloadable files.
            </p>
          ) : (
            <div className="max-h-[420px] space-y-2 overflow-y-auto pr-1">
              {jobs.map((job) => {
                const active = activeDetail?.job.id === job.id;
                return (
                  <div
                    key={job.id}
                    onClick={() => void onSelectJob(job.id)}
                    className={`group flex cursor-pointer items-start justify-between gap-2 rounded-xl border p-3 transition ${
                      active
                        ? "border-white/35 bg-white/[0.08]"
                        : "border-white/[0.07] bg-[#15151A] hover:border-white/20"
                    }`}
                  >
                    <div className="min-w-0 flex-1">
                      <div className="truncate font-medium text-white">
                        {job.rootUrl}
                      </div>
                      <div className="mt-1 text-[11px] text-zinc-400">
                        {job.resourcesFound} {job.resourcesFound === 1 ? "file" : "files"} ·{" "}
                        {job.pagesVisited} {job.pagesVisited === 1 ? "page" : "pages"}
                      </div>
                      {job.errorMessage && (
                        <div className="mt-1 line-clamp-2 text-[10.5px] text-rose-300">
                          {job.errorMessage}
                        </div>
                      )}
                    </div>
                    <button
                      type="button"
                      title="Remove scan"
                      onClick={(e) => {
                        e.stopPropagation();
                        void onDeleteJob(job.id);
                      }}
                      className="rounded-lg p-1 text-zinc-500 opacity-0 transition hover:bg-white/[0.08] hover:text-rose-300 group-hover:opacity-100"
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                    </button>
                  </div>
                );
              })}
            </div>
          )}
        </div>

        {/* Discovered Files Panel */}
        <div className="av-card space-y-3 p-4 lg:col-span-8">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              <h3 className="font-semibold text-white">Discovered Files</h3>
              {activeDetail && (
                <span className="rounded-full border border-white/10 bg-white/[0.05] px-2 py-0.5 text-[10.5px] text-zinc-300">
                  {resourceUrls.length}
                </span>
              )}
            </div>

            {resourceUrls.length > 0 && (
              <div className="flex flex-wrap items-center gap-2">
                <input
                  type="text"
                  placeholder="Filter files…"
                  value={filterText}
                  onChange={(e) => setFilterText(e.target.value)}
                  className="w-44 rounded-lg border border-white/[0.10] bg-[#09090C] px-2.5 py-1.5 text-[11px] text-zinc-100 outline-none focus:border-white/40"
                />
                <button
                  type="button"
                  onClick={toggleAllFiltered}
                  className="inline-flex items-center gap-1.5 rounded-full border border-white/[0.12] bg-[#16161C] px-3 py-1.5 text-[11px] text-zinc-200 hover:border-white/30"
                >
                  {filteredResources.length > 0 &&
                  filteredResources.every((u) => selectedIds[u.id]) ? (
                    <CheckSquare className="h-3.5 w-3.5" />
                  ) : (
                    <Square className="h-3.5 w-3.5" />
                  )}
                  Select All
                </button>
                <button
                  type="button"
                  disabled={queueing || selectedCount === 0}
                  onClick={() => void handleDownloadSelected()}
                  className="inline-flex items-center gap-1.5 rounded-full bg-white px-4 py-1.5 font-semibold text-[#09090B] transition hover:bg-zinc-200 disabled:opacity-45"
                >
                  <Download className="h-3.5 w-3.5" />
                  Download Selected ({selectedCount})
                </button>
              </div>
            )}
          </div>

          {activeDetail?.job.errorMessage && (
            <div className="rounded-xl border border-amber-400/30 bg-amber-500/10 px-3.5 py-2.5 text-[11px] text-amber-200">
              {activeDetail.job.errorMessage}
            </div>
          )}

          {!activeDetail ? (
            <div className="py-16 text-center text-zinc-500">
              Select a scan on the left or scan a new webpage to preview files.
            </div>
          ) : filteredResources.length === 0 ? (
            <div className="py-16 text-center text-zinc-500">
              No downloadable files matched on this page. Try switching the filter above to{" "}
              <strong className="text-zinc-300">All Files</strong> or increasing link depth.
            </div>
          ) : (
            <div className="max-h-[420px] divide-y divide-white/[0.05] overflow-y-auto rounded-xl border border-white/[0.06] bg-[#09090C]">
              {filteredResources.map((u) => {
                const checked = Boolean(selectedIds[u.id]);
                const alreadyQueued = Boolean(u.queuedDownloadId);
                return (
                  <div
                    key={u.id}
                    className="flex items-center justify-between gap-3 px-3.5 py-2.5 transition hover:bg-white/[0.03]"
                  >
                    <label className="flex min-w-0 flex-1 cursor-pointer items-center gap-3">
                      <input
                        type="checkbox"
                        checked={checked}
                        onChange={(e) =>
                          setSelectedIds((prev) => ({
                            ...prev,
                            [u.id]: e.target.checked,
                          }))
                        }
                        className="h-3.5 w-3.5 shrink-0 accent-white"
                      />
                      <span className="flex h-7 w-11 shrink-0 items-center justify-center rounded-md border border-white/10 bg-white/[0.04] font-mono text-[9.5px] font-bold text-zinc-300">
                        {extractExtBadge(u.rawUrl)}
                      </span>
                      <div className="min-w-0">
                        <div className="truncate font-medium text-zinc-100">
                          {extractFileName(u.rawUrl)}
                        </div>
                        <div className="truncate text-[10.5px] text-zinc-500">
                          {u.rawUrl}
                        </div>
                      </div>
                    </label>

                    {alreadyQueued ? (
                      <span className="shrink-0 rounded-full border border-emerald-400/30 bg-emerald-500/10 px-2.5 py-0.5 text-[10px] font-medium text-emerald-300">
                        Added
                      </span>
                    ) : (
                      <button
                        type="button"
                        disabled={queueing}
                        onClick={() =>
                          void onQueueSelected(activeDetail.job.id, [u.id])
                        }
                        className="shrink-0 rounded-full border border-white/15 bg-white/[0.05] px-3 py-1 text-[11px] font-medium text-zinc-200 transition hover:border-white/40 hover:bg-white hover:text-[#09090B]"
                      >
                        Download
                      </button>
                    )}
                  </div>
                );
              })}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
