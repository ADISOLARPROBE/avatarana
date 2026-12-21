import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  Activity,
  CheckCircle2,
  ChevronDown,
  ChevronUp,
  Download as DownloadIcon,
  ExternalLink,
  FolderOpen,
  Gauge,
  Pause,
  Play,
  RotateCcw,
  Sliders,
  X,
} from "lucide-react";
import logoImg from "../assets/logo.png";
import { api } from "../lib/tauri";
import { formatBytes, formatEta, formatSpeed } from "../lib/format";
import { playCompletionSound, playFailureSound } from "../lib/sounds";
import type {
  AppSettings,
  Category,
  Download,
  DownloadSegment,
  IncomingDownloadPrompt,
} from "../types";

type MiniTab = "status" | "limiter" | "completion";

const SEGMENT_PILL_TICKS = 10;

export function MiniDownloadWindow({
  downloadId: initialDownloadId,
  promptId,
}: {
  downloadId?: string;
  promptId?: string;
}) {
  const [activeDownloadId, setActiveDownloadId] = useState<string | null>(
    initialDownloadId ?? null
  );
  const [prompt, setPrompt] = useState<IncomingDownloadPrompt | null>(null);
  const [promptFileName, setPromptFileName] = useState("");
  const [promptNameDirty, setPromptNameDirty] = useState(false);
  const [promptCategoryId, setPromptCategoryId] = useState("");
  const [promptSegments, setPromptSegments] = useState(0);
  const [categories, setCategories] = useState<Category[]>([]);
  const [startingPrompt, setStartingPrompt] = useState(false);

  const [download, setDownload] = useState<Download | null>(null);
  const [segments, setSegments] = useState<DownloadSegment[]>([]);
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [activeTab, setActiveTab] = useState<MiniTab>("status");
  const [showDetails, setShowDetails] = useState(true);
  const [speedSamples, setSpeedSamples] = useState<number[]>([0, 0]);
  const [customKbps, setCustomKbps] = useState("");
  const [playChime, setPlayChime] = useState(
    () => localStorage.getItem("avatarana.sound") !== "false"
  );
  const [autoOpenFolder, setAutoOpenFolder] = useState(false);
  const [autoCloseDone, setAutoCloseDone] = useState(false);
  const [dontShowAgain, setDontShowAgain] = useState(false);
  const [actionBusy, setActionBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const autoOpenRef = useRef(autoOpenFolder);
  autoOpenRef.current = autoOpenFolder;
  const autoCloseRef = useRef(autoCloseDone);
  autoCloseRef.current = autoCloseDone;
  const chimeRef = useRef(playChime);
  chimeRef.current = playChime;
  const handledCompletionRef = useRef(false);

  useEffect(() => {
    if (!promptId || activeDownloadId) return;
    void api
      .getPromptById(promptId)
      .then((item) => {
        if (!item) {
          setError("Download request expired or was already handled.");
          return;
        }
        setPrompt(item);
        if (item.fileName) {
          setPromptFileName(item.fileName);
        }
      })
      .catch((err) =>
        setError(err instanceof Error ? err.message : String(err))
      );

    void api
      .listCategories()
      .then(setCategories)
      .catch(() => {});

    let unlistenUpdate: (() => void) | undefined;
    void api
      .subscribeDownloadPromptUpdates((updated) => {
        setPrompt((prev) => {
          if (
            prev &&
            prev.browserDownloadId !== null &&
            prev.browserDownloadId === updated.browserDownloadId
          ) {
            if (!promptNameDirty && updated.fileName) {
              setPromptFileName(updated.fileName);
            }
            return {
              ...prev,
              url: updated.url || prev.url,
              fileName: updated.fileName ?? prev.fileName,
              fileSize: updated.fileSize ?? prev.fileSize,
              mime: updated.mime ?? prev.mime,
            };
          }
          return prev;
        });
      })
      .then((fn) => {
        unlistenUpdate = fn;
      });
    return () => {
      if (unlistenUpdate) unlistenUpdate();
    };
  }, [promptId, activeDownloadId, promptNameDirty]);

  const loadDetail = useCallback(async () => {
    if (!activeDownloadId) return;
    try {
      const detail = await api.getDownload(activeDownloadId);
      setDownload(detail.download);
      setSegments(detail.segments);
      if (detail.download.status === "completed") {
        handledCompletionRef.current = true;
      }
      setError(null);
    } catch (err: unknown) {
      setError(err instanceof Error ? err.message : String(err));
    }
  }, [activeDownloadId]);

  useEffect(() => {
    if (activeDownloadId) {
      void loadDetail();
    }
    void api
      .getSettings()
      .then((s) => {
        setSettings(s);
        if (!s.autoOptimizeSpeed && s.defaultSegments > 0) {
          setPromptSegments(s.defaultSegments);
        }
        if (s.maxSpeedBps > 0) {
          setCustomKbps(String(Math.round(s.maxSpeedBps / 1024)));
        }
      })
      .catch(() => {});
  }, [activeDownloadId, loadDetail]);

  useEffect(() => {
    if (!activeDownloadId) return;
    let unlisten: (() => void) | undefined;
    void api
      .subscribeEvents((ev) => {
        if ("download_id" in ev && ev.download_id !== activeDownloadId) {
          return;
        }
        if (ev.type === "progress") {
          setDownload((prev) =>
            prev
              ? {
                  ...prev,
                  downloadedBytes: ev.downloaded_bytes,
                  totalBytes: ev.total_bytes,
                  speedBps: ev.speed_bps,
                  etaSeconds: ev.eta_seconds,
                  activeSegments: ev.active_segments,
                  status: "downloading",
                }
              : prev
          );
          setSpeedSamples((prev) => [...prev.slice(-39), ev.speed_bps]);
        } else if (ev.type === "completed") {
          if (!handledCompletionRef.current) {
            handledCompletionRef.current = true;
            playCompletionSound(chimeRef.current);
            if (autoOpenRef.current) {
              void api.openContainingFolder(activeDownloadId);
            }
            if (autoCloseRef.current) {
              setTimeout(() => void api.closeMiniWindow(), 1200);
            }
          }
          void loadDetail();
        } else if (ev.type === "failed") {
          playFailureSound(chimeRef.current);
          void loadDetail();
        } else {
          void loadDetail();
        }
      })
      .then((fn) => {
        unlisten = fn;
      });

    return () => {
      if (unlisten) unlisten();
    };
  }, [activeDownloadId, loadDetail]);

  // Periodically refresh segment byte-range slices while transfer is running.
  const isActive =
    download?.status === "downloading" ||
    download?.status === "preparing" ||
    download?.status === "queued" ||
    download?.status === "verifying" ||
    download?.status === "retrying";

  useEffect(() => {
    if (!isActive) return;
    const timer = setInterval(() => {
      void loadDetail();
    }, 300);
    return () => clearInterval(timer);
  }, [isActive, loadDetail]);

  const pct = useMemo(() => {
    if (!download) return 0;
    if (download.status === "completed") return 100;
    if (!download.totalBytes || download.totalBytes <= 0) return 0;
    return Math.min(100, (download.downloadedBytes / download.totalBytes) * 100);
  }, [download]);

  const peakSpeed = useMemo(
    () => Math.max(1, ...speedSamples),
    [speedSamples]
  );

  const sparklinePath = useMemo(() => {
    const pts = speedSamples.length >= 2 ? speedSamples : [0, 0];
    const w = 320;
    const h = 48;
    return pts
      .map((val, idx) => {
        const x = (idx / Math.max(1, pts.length - 1)) * w;
        const y = h - Math.min(1, val / peakSpeed) * (h - 6) - 3;
        return `${idx === 0 ? "M" : "L"}${x.toFixed(1)},${y.toFixed(1)}`;
      })
      .join(" ");
  }, [speedSamples, peakSpeed]);

  const applySpeedLimitBps = async (bps: number) => {
    const clamped = Math.max(0, Math.round(bps));
    const updated = await api.updateSettings({ maxSpeedBps: clamped });
    setSettings(updated);
    setCustomKbps(clamped > 0 ? String(Math.round(clamped / 1024)) : "");
  };

  const handlePauseOrResume = async () => {
    if (!download || actionBusy) return;
    setActionBusy(true);
    try {
      if (isActive) {
        await api.pauseDownload(download.id);
      } else if (download.status === "paused") {
        await api.resumeDownload(download.id);
      } else if (download.status === "failed" || download.status === "cancelled") {
        await api.retryDownload(download.id);
      }
      await loadDetail();
    } finally {
      setActionBusy(false);
    }
  };

  const handleCancel = async () => {
    if (!download || actionBusy) return;
    setActionBusy(true);
    try {
      await api.cancelDownload(download.id);
      await loadDetail();
    } finally {
      setActionBusy(false);
    }
  };

  const totalBytes = download?.totalBytes ?? 0;
  const displayName =
    download?.fileName ||
    (() => {
      try {
        return (
          decodeURIComponent(
            new URL(download?.sourceUrl ?? "").pathname.split("/").pop() || ""
          ) || "Transferring…"
        );
      } catch {
        return "Transferring…";
      }
    })();

  const statusMeta = (() => {
    switch (download?.status) {
      case "downloading":
        return {
          label: "Receiving data",
          dot: "bg-emerald-400 animate-pulse",
          pill: "border-emerald-400/30 bg-emerald-500/10 text-emerald-300",
        };
      case "verifying":
        return {
          label: "Verifying integrity",
          dot: "bg-white animate-pulse",
          pill: "border-white/25 bg-white/[0.08] text-white",
        };
      case "paused":
        return {
          label: "Paused",
          dot: "bg-amber-400",
          pill: "border-amber-400/30 bg-amber-500/10 text-amber-300",
        };
      case "completed":
        return {
          label: "Completed",
          dot: "bg-emerald-400",
          pill: "border-emerald-400/30 bg-emerald-500/10 text-emerald-200",
        };
      case "failed":
        return {
          label: "Failed",
          dot: "bg-rose-400",
          pill: "border-rose-400/30 bg-rose-500/10 text-rose-300",
        };
      case "cancelled":
        return {
          label: "Cancelled",
          dot: "bg-zinc-400",
          pill: "border-white/15 bg-white/[0.05] text-zinc-400",
        };
      default:
        return {
          label: "Connecting",
          dot: "bg-white animate-pulse",
          pill: "border-white/20 bg-white/[0.07] text-zinc-200",
        };
    }
  })();

  const handleStartPromptDownload = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!prompt || startingPrompt) return;
    setStartingPrompt(true);
    setError(null);
    try {
      const created = await api.addDownload({
        url: prompt.url,
        fileName: promptFileName.trim() || undefined,
        categoryId: promptCategoryId || undefined,
        requestedSegments: promptSegments > 0 ? promptSegments : undefined,
        customHeaders: prompt.referrer
          ? [["Referer", prompt.referrer]]
          : undefined,
        startImmediately: true,
      });
      if (promptId) {
        void api.dismissPrompt(promptId);
      }
      setActiveDownloadId(created.id);
    } catch (err: unknown) {
      const msg =
        typeof err === "object" && err && "message" in err
          ? String((err as { message: unknown }).message)
          : String(err);
      setError(msg);
      setStartingPrompt(false);
    }
  };

  if (!activeDownloadId) {
    const promptHost = (() => {
      try {
        return new URL(prompt?.url ?? "").hostname || "Incoming File";
      } catch {
        return "Incoming File";
      }
    })();

    return (
      <div className="flex h-screen select-none flex-col overflow-hidden bg-[#09090C] text-xs text-zinc-100">
        <header className="flex items-center justify-between gap-2 border-b border-white/[0.07] bg-[#0B0B0E] px-4 py-2.5">
          <div className="flex items-center gap-2.5">
            <img
              src={logoImg}
              alt="Avatarana"
              className="h-7 w-7 rounded-full border border-white/20 object-cover"
            />
            <div>
              <span className="text-[13px] font-semibold text-white">
                Download with Avatarana
              </span>
              <p className="font-mono text-[10px] text-zinc-500">{promptHost}</p>
            </div>
          </div>

          <button
            type="button"
            onClick={() => void api.showMainWindow()}
            title="Open Full Avatarana Window"
            className="inline-flex items-center gap-1 rounded-full border border-white/[0.12] bg-[#14141A] px-2.5 py-1 text-[10.5px] font-medium text-zinc-300 transition hover:border-white/30 hover:text-white"
          >
            <ExternalLink className="h-3 w-3" />
            Full UI
          </button>
        </header>

        <form
          onSubmit={(e) => void handleStartPromptDownload(e)}
          className="flex flex-1 flex-col justify-between gap-3 overflow-y-auto p-4"
        >
          <div className="space-y-3">
            {error && (
              <div className="rounded-xl border border-rose-500/30 bg-rose-500/10 px-3 py-2 text-[11px] text-rose-300">
                {error}
              </div>
            )}

            <div className="rounded-2xl border border-white/[0.08] bg-[#111116] p-3.5 space-y-3">
              <div className="flex items-center justify-between gap-2 text-[11px] text-zinc-400">
                <span>
                  Size:{" "}
                  <strong className="font-mono text-zinc-200">
                    {prompt?.fileSize && prompt.fileSize > 0
                      ? formatBytes(prompt.fileSize)
                      : "Auto-detect"}
                  </strong>
                </span>
                <span className="rounded-full border border-white/15 bg-white/[0.05] px-2 py-0.5 font-mono text-[10px] text-zinc-300">
                  {prompt?.mime || "Binary / File"}
                </span>
              </div>

              <div>
                <label className="mb-1 block text-[10px] uppercase tracking-wider text-zinc-500">
                  Source URL
                </label>
                <div className="max-h-14 overflow-hidden break-all rounded-lg border border-white/[0.07] bg-[#09090C] px-2.5 py-2 font-mono text-[10.5px] text-zinc-400">
                  {prompt?.url ?? "Preparing…"}
                </div>
              </div>

              <div>
                <label className="mb-1 block text-[10px] uppercase tracking-wider text-zinc-400">
                  File Name
                </label>
                <input
                  type="text"
                  autoFocus
                  placeholder="Auto-detect from server"
                  value={promptFileName}
                  onChange={(e) => {
                    setPromptNameDirty(true);
                    setPromptFileName(e.target.value);
                  }}
                  className="w-full rounded-lg border border-white/[0.12] bg-[#09090C] px-3 py-2 text-zinc-100 outline-none focus:border-white/50"
                />
              </div>

              <div className="grid grid-cols-2 gap-2.5">
                <div>
                  <label className="mb-1 block text-[10px] uppercase tracking-wider text-zinc-400">
                    Category
                  </label>
                  <select
                    value={promptCategoryId}
                    onChange={(e) => setPromptCategoryId(e.target.value)}
                    className="w-full rounded-lg border border-white/[0.12] bg-[#09090C] px-2.5 py-2 text-zinc-100 outline-none focus:border-white/50"
                  >
                    <option value="">Auto-detect</option>
                    {categories.map((c) => (
                      <option key={c.id} value={c.id}>
                        {c.name}
                      </option>
                    ))}
                  </select>
                </div>
                <div>
                  <label className="mb-1 block text-[10px] uppercase tracking-wider text-zinc-400">
                    Connections
                  </label>
                  <select
                    value={promptSegments}
                    onChange={(e) => setPromptSegments(Number(e.target.value))}
                    className="w-full rounded-lg border border-white/[0.12] bg-[#09090C] px-2.5 py-2 text-zinc-100 outline-none focus:border-white/50"
                  >
                    <option value={0}>Auto (Fastest)</option>
                    <option value={8}>8 Streams</option>
                    <option value={16}>16 Streams</option>
                    <option value={32}>32 Streams (Turbo)</option>
                  </select>
                </div>
              </div>
            </div>
          </div>

          <div className="flex items-center justify-center gap-2.5 pt-1">
            <button
              type="button"
              onClick={() => {
                if (promptId) void api.dismissPrompt(promptId);
                void api.closeMiniWindow();
              }}
              className="rounded-full border border-white/[0.14] bg-[#16161C] px-5 py-2 font-medium text-zinc-300 transition hover:border-white/30 hover:text-white"
            >
              Cancel
            </button>
            <button
              type="submit"
              disabled={!prompt || startingPrompt}
              className="inline-flex items-center gap-2 rounded-full bg-white px-7 py-2 font-semibold text-[#09090B] shadow-[0_0_20px_rgba(255,255,255,0.22)] transition hover:bg-zinc-200 disabled:opacity-50"
            >
              <DownloadIcon className="h-3.5 w-3.5" />
              {startingPrompt ? "Starting…" : "Download Now"}
            </button>
          </div>
        </form>
      </div>
    );
  }

  return (
    <div className="flex h-screen select-none flex-col overflow-hidden bg-[#09090C] text-xs text-zinc-100">
      {/* Compact Header */}
      <header className="flex items-center justify-between gap-2 border-b border-white/[0.07] bg-[#0B0B0E] px-4 py-2.5">
        <div className="flex min-w-0 items-center gap-2.5">
          <img
            src={logoImg}
            alt="Avatarana"
            className="h-7 w-7 shrink-0 rounded-full border border-white/20 object-cover"
          />
          <div className="min-w-0">
            <div className="flex items-center gap-2">
              <span className="truncate text-[13px] font-semibold text-white">
                {displayName}
              </span>
              <span className="shrink-0 rounded-full border border-white/15 bg-white/[0.06] px-2 py-0.5 font-mono text-[10px] font-semibold text-white">
                {pct.toFixed(1)}%
              </span>
            </div>
            <p className="truncate font-mono text-[10px] text-zinc-500">
              {download?.finalUrl ?? download?.sourceUrl ?? activeDownloadId}
            </p>
          </div>
        </div>

        <button
          type="button"
          onClick={() => void api.showMainWindow()}
          title="Open Full Avatarana Window"
          className="inline-flex shrink-0 items-center gap-1 rounded-full border border-white/[0.12] bg-[#14141A] px-2.5 py-1 text-[10.5px] font-medium text-zinc-300 transition hover:border-white/30 hover:text-white"
        >
          <ExternalLink className="h-3 w-3" />
          Full UI
        </button>
      </header>

      {/* Segmented View Tabs */}
      <div className="flex items-center justify-between border-b border-white/[0.06] bg-[#0B0B0E] px-4 py-1.5">
        <div className="inline-flex rounded-lg border border-white/[0.08] bg-[#111116] p-0.5">
          <button
            type="button"
            onClick={() => setActiveTab("status")}
            className={`inline-flex items-center gap-1.5 rounded-md px-2.5 py-1 text-[11px] font-medium transition ${
              activeTab === "status"
                ? "bg-white text-[#09090B] shadow-xs"
                : "text-zinc-400 hover:text-zinc-200"
            }`}
          >
            <Activity className="h-3 w-3" />
            Download Status
          </button>
          <button
            type="button"
            onClick={() => setActiveTab("limiter")}
            className={`inline-flex items-center gap-1.5 rounded-md px-2.5 py-1 text-[11px] font-medium transition ${
              activeTab === "limiter"
                ? "bg-white text-[#09090B] shadow-xs"
                : "text-zinc-400 hover:text-zinc-200"
            }`}
          >
            <Gauge className="h-3 w-3" />
            Speed Limiter
          </button>
          <button
            type="button"
            onClick={() => setActiveTab("completion")}
            className={`inline-flex items-center gap-1.5 rounded-md px-2.5 py-1 text-[11px] font-medium transition ${
              activeTab === "completion"
                ? "bg-white text-[#09090B] shadow-xs"
                : "text-zinc-400 hover:text-zinc-200"
            }`}
          >
            <Sliders className="h-3 w-3" />
            On Completion
          </button>
        </div>

        <span
          className={`inline-flex items-center gap-1.5 rounded-full border px-2.5 py-0.5 text-[10.5px] font-medium ${statusMeta.pill}`}
        >
          <span className={`h-1.5 w-1.5 rounded-full ${statusMeta.dot}`} />
          {statusMeta.label}
        </span>
      </div>

      {/* Scrollable Body */}
      <div className="flex-1 space-y-3 overflow-y-auto p-4">
        {error && (
          <div className="rounded-xl border border-rose-500/30 bg-rose-500/10 px-3 py-2 text-[11px] text-rose-300">
            {error}
          </div>
        )}

        {activeTab === "status" && (
          <>
            {/* Hero Telemetry Card */}
            <div className="rounded-2xl border border-white/[0.08] bg-[#111116] p-3.5 shadow-[0_8px_24px_rgba(0,0,0,0.4)]">
              <div className="flex items-end justify-between gap-3">
                <div>
                  <div className="flex items-baseline gap-2">
                    <span className="font-mono text-2xl font-bold tracking-tight text-white">
                      {download?.status === "completed"
                        ? formatBytes(download.totalBytes ?? download.downloadedBytes)
                        : formatSpeed(download?.speedBps ?? 0)}
                    </span>
                    <span className="text-[11px] text-zinc-400">
                      {download?.status === "completed"
                        ? "saved to disk"
                        : `${formatBytes(download?.downloadedBytes ?? 0)} of ${
                            download?.totalBytes ? formatBytes(download.totalBytes) : "?"
                          }`}
                    </span>
                  </div>
                  <div className="mt-1 flex flex-wrap items-center gap-x-3 gap-y-0.5 text-[11px] text-zinc-400">
                    <span>
                      Time left:{" "}
                      <strong className="font-mono text-zinc-200">
                        {download?.status === "completed"
                          ? "Done"
                          : formatEta(download?.etaSeconds ?? null)}
                      </strong>
                    </span>
                    <span>
                      Resume:{" "}
                      <strong className="text-zinc-200">
                        {download?.acceptRanges ? "Yes (Byte-Range)" : "Single-Stream"}
                      </strong>
                    </span>
                    <span>
                      Streams:{" "}
                      <strong className="font-mono text-zinc-200">
                        {download?.activeSegments || segments.length || 1}
                      </strong>
                    </span>
                  </div>
                </div>

                {/* Live Speed Curve Sparkline */}
                <div className="w-36 shrink-0 rounded-lg border border-white/[0.06] bg-[#09090C] p-1.5">
                  <div className="mb-0.5 flex items-center justify-between text-[9px] text-zinc-500">
                    <span>THROUGHPUT</span>
                    <span className="font-mono text-zinc-300">
                      pk {formatSpeed(peakSpeed)}
                    </span>
                  </div>
                  <svg viewBox="0 0 320 48" className="h-9 w-full overflow-visible">
                    <line
                      x1="0"
                      y1="24"
                      x2="320"
                      y2="24"
                      stroke="rgba(255,255,255,0.06)"
                      strokeDasharray="3 3"
                    />
                    <path
                      d={sparklinePath}
                      fill="none"
                      stroke="#ffffff"
                      strokeWidth="2"
                      strokeLinecap="round"
                      strokeLinejoin="round"
                    />
                  </svg>
                </div>
              </div>

              {/* Main Progress Bar */}
              <div className="mt-3 h-2 w-full overflow-hidden rounded-full bg-white/[0.08]">
                <div
                  className={`h-full rounded-full transition-all duration-150 ${
                    download?.status === "failed"
                      ? "bg-rose-400"
                      : download?.status === "completed"
                      ? "bg-emerald-400"
                      : "bg-gradient-to-r from-zinc-300 via-white to-white shadow-[0_0_12px_rgba(255,255,255,0.45)]"
                  }`}
                  style={{ width: `${pct}%` }}
                />
              </div>

              {download?.errorMessage && (
                <div className="mt-2 rounded-lg border border-rose-500/30 bg-rose-500/10 px-2.5 py-1.5 text-[11px] text-rose-300">
                  {download.errorMessage}
                </div>
              )}

              {/* Control Actions */}
              <div className="mt-3 flex flex-wrap items-center justify-between gap-2">
                <button
                  type="button"
                  onClick={() => setShowDetails((v) => !v)}
                  className="inline-flex items-center gap-1 rounded-full border border-white/[0.12] bg-[#18181F] px-3 py-1.5 text-[11px] font-medium text-zinc-200 transition hover:border-white/30 hover:text-white"
                >
                  {showDetails ? (
                    <>
                      <ChevronUp className="h-3.5 w-3.5" />
                      Hide Connections
                    </>
                  ) : (
                    <>
                      <ChevronDown className="h-3.5 w-3.5" />
                      Show Connections ({segments.length})
                    </>
                  )}
                </button>

                <div className="flex items-center gap-2">
                  {download?.status === "completed" && (
                    <button
                      type="button"
                      onClick={() => void api.openContainingFolder(download.id)}
                      className="inline-flex items-center gap-1.5 rounded-full bg-white px-3.5 py-1.5 text-[11px] font-semibold text-[#09090B] transition hover:bg-zinc-200"
                    >
                      <FolderOpen className="h-3.5 w-3.5" />
                      Open Folder
                    </button>
                  )}

                  {(isActive ||
                    download?.status === "paused" ||
                    download?.status === "failed" ||
                    download?.status === "cancelled") && (
                    <button
                      type="button"
                      disabled={actionBusy}
                      onClick={() => void handlePauseOrResume()}
                      className="inline-flex items-center gap-1.5 rounded-full bg-white px-3.5 py-1.5 text-[11px] font-semibold text-[#09090B] transition hover:bg-zinc-200 disabled:opacity-50"
                    >
                      {isActive ? (
                        <>
                          <Pause className="h-3.5 w-3.5" />
                          Pause
                        </>
                      ) : download?.status === "paused" ? (
                        <>
                          <Play className="h-3.5 w-3.5" />
                          Resume
                        </>
                      ) : (
                        <>
                          <RotateCcw className="h-3.5 w-3.5" />
                          Retry
                        </>
                      )}
                    </button>
                  )}

                  {(isActive || download?.status === "paused") && (
                    <button
                      type="button"
                      disabled={actionBusy}
                      onClick={() => void handleCancel()}
                      className="inline-flex items-center gap-1 rounded-full border border-white/[0.12] bg-[#18181F] px-3 py-1.5 text-[11px] font-medium text-zinc-300 transition hover:border-rose-400/40 hover:text-rose-300 disabled:opacity-50"
                    >
                      <X className="h-3.5 w-3.5" />
                      Cancel
                    </button>
                  )}

                  {download?.status === "completed" && (
                    <div className="flex flex-wrap items-center gap-3">
                      <label className="flex cursor-pointer items-center gap-1.5 text-[11px] text-zinc-400 transition hover:text-zinc-200">
                        <input
                          type="checkbox"
                          checked={dontShowAgain}
                          onChange={(e) => {
                            const checked = e.target.checked;
                            setDontShowAgain(checked);
                            void api.updateSettings({ showMiniWindow: !checked });
                          }}
                          className="h-3.5 w-3.5 accent-white"
                        />
                        <span>Don&apos;t show again</span>
                      </label>
                      <button
                        type="button"
                        onClick={() => void api.closeMiniWindow()}
                        className="inline-flex items-center gap-1 rounded-full border border-white/[0.12] bg-[#18181F] px-3 py-1.5 text-[11px] font-medium text-zinc-300 transition hover:text-white"
                      >
                        <CheckCircle2 className="h-3.5 w-3.5 text-emerald-400" />
                        Done
                      </button>
                    </div>
                  )}
                </div>
              </div>
            </div>

            {/* Concurrent Parallel Segment Map & Table */}
            {showDetails && (
              <div className="rounded-2xl border border-white/[0.08] bg-[#111116] p-3.5">
                <div className="mb-2 flex items-center justify-between text-[11px]">
                  <span className="font-medium text-zinc-200">
                    Start positions &amp; concurrent connection progress
                  </span>
                  <span className="font-mono text-[10px] text-zinc-500">
                    {segments.length} worker slice{segments.length === 1 ? "" : "s"}
                  </span>
                </div>

                {/* Byte-Range Strip */}
                <div className="relative h-4 w-full overflow-hidden rounded-lg border border-white/[0.08] bg-[#08080A]">
                  {totalBytes > 0 && segments.length > 0 ? (
                    segments.map((seg) => {
                      const end = seg.endByte ?? totalBytes - 1;
                      const span = Math.max(1, end - seg.startByte + 1);
                      const leftPct = (seg.startByte / totalBytes) * 100;
                      const widthPct = (span / totalBytes) * 100;
                      const filledPct = Math.min(
                        100,
                        (seg.downloadedBytes / span) * 100
                      );
                      const barColor =
                        seg.status === "completed"
                          ? "bg-emerald-400/90"
                          : seg.status === "failed"
                          ? "bg-rose-400/90"
                          : seg.status === "paused"
                          ? "bg-amber-400/80"
                          : "bg-white";
                      return (
                        <div
                          key={seg.id}
                          style={{ left: `${leftPct}%`, width: `${widthPct}%` }}
                          className="absolute inset-y-0 border-r border-black/60"
                          title={`#${seg.segmentIndex + 1}: ${formatBytes(
                            seg.downloadedBytes
                          )} / ${formatBytes(span)}`}
                        >
                          <div
                            className={`h-full transition-all duration-150 ${barColor}`}
                            style={{ width: `${filledPct}%` }}
                          />
                        </div>
                      );
                    })
                  ) : (
                    <div
                      className="h-full bg-white transition-all duration-150"
                      style={{ width: `${pct}%` }}
                    />
                  )}
                </div>

                {/* Connections Table */}
                <div className="mt-2.5 max-h-40 overflow-y-auto rounded-xl border border-white/[0.07] bg-[#09090C]">
                  <table className="w-full text-left text-[11px]">
                    <thead className="sticky top-0 border-b border-white/[0.06] bg-[#121217] text-[10px] uppercase tracking-wider text-zinc-500">
                      <tr>
                        <th className="px-2.5 py-1.5">N.</th>
                        <th className="px-2.5 py-1.5">Downloaded</th>
                        <th className="px-2.5 py-1.5">Stream Progress</th>
                        <th className="px-2.5 py-1.5 text-right">Info</th>
                      </tr>
                    </thead>
                    <tbody className="divide-y divide-white/[0.04]">
                      {segments.length === 0 ? (
                        <tr>
                          <td colSpan={4} className="px-3 py-3 text-center text-zinc-500">
                            {download?.status === "completed"
                              ? "All byte ranges verified and assembled cleanly."
                              : "Negotiating byte ranges with server…"}
                          </td>
                        </tr>
                      ) : (
                        segments.map((seg) => {
                          const segTotal =
                            seg.endByte !== null
                              ? Math.max(1, seg.endByte - seg.startByte + 1)
                              : 0;
                          const segRatio =
                            seg.status === "completed"
                              ? 1
                              : segTotal > 0
                              ? Math.min(1, seg.downloadedBytes / segTotal)
                              : 0;
                          const litTicks = Math.round(segRatio * SEGMENT_PILL_TICKS);
                          const infoLabel =
                            seg.status === "downloading"
                              ? "Receiving data…"
                              : seg.status === "completed"
                              ? "Completed"
                              : seg.status === "paused"
                              ? "Paused"
                              : seg.status === "failed"
                              ? "Retrying"
                              : "Queued";
                          return (
                            <tr key={seg.id} className="hover:bg-white/[0.02]">
                              <td className="px-2.5 py-1.5 font-mono text-zinc-400">
                                {seg.segmentIndex + 1}
                              </td>
                              <td className="px-2.5 py-1.5 font-mono text-zinc-200">
                                {formatBytes(seg.downloadedBytes)}
                              </td>
                              <td className="px-2.5 py-1.5">
                                <div className="flex items-center gap-0.5">
                                  {Array.from({ length: SEGMENT_PILL_TICKS }).map(
                                    (_, tickIdx) => (
                                      <span
                                        key={tickIdx}
                                        className={`h-2.5 w-1.5 rounded-[2px] ${
                                          tickIdx < litTicks
                                            ? seg.status === "completed"
                                              ? "bg-emerald-400"
                                              : seg.status === "paused"
                                              ? "bg-amber-400"
                                              : "bg-white"
                                            : "bg-white/[0.10]"
                                        }`}
                                      />
                                    )
                                  )}
                                  <span className="ml-1.5 font-mono text-[10px] text-zinc-400">
                                    {Math.round(segRatio * 100)}%
                                  </span>
                                </div>
                              </td>
                              <td className="px-2.5 py-1.5 text-right text-zinc-300">
                                {infoLabel}
                              </td>
                            </tr>
                          );
                        })
                      )}
                    </tbody>
                  </table>
                </div>
              </div>
            )}
          </>
        )}

        {activeTab === "limiter" && (
          <div className="space-y-3 rounded-2xl border border-white/[0.08] bg-[#111116] p-4">
            <div className="flex items-center justify-between">
              <div>
                <h3 className="text-[13px] font-semibold text-white">
                  Live Bandwidth Limiter
                </h3>
                <p className="text-[11px] text-zinc-400">
                  Applies immediately across all active concurrent connections.
                </p>
              </div>
              <span className="rounded-full border border-white/15 bg-white/[0.06] px-2.5 py-0.5 font-mono text-[10.5px] text-white">
                {settings && settings.maxSpeedBps > 0
                  ? `${formatSpeed(settings.maxSpeedBps)}`
                  : "Unlimited"}
              </span>
            </div>

            <div className="flex flex-wrap gap-1.5">
              {[
                { label: "Unlimited", bps: 0 },
                { label: "512 KB/s", bps: 512 * 1024 },
                { label: "1 MB/s", bps: 1024 * 1024 },
                { label: "2 MB/s", bps: 2 * 1024 * 1024 },
                { label: "5 MB/s", bps: 5 * 1024 * 1024 },
                { label: "10 MB/s", bps: 10 * 1024 * 1024 },
              ].map((preset) => {
                const active = settings?.maxSpeedBps === preset.bps;
                return (
                  <button
                    key={preset.label}
                    type="button"
                    onClick={() => void applySpeedLimitBps(preset.bps)}
                    className={`rounded-full border px-3 py-1 text-[11px] font-medium transition ${
                      active
                        ? "border-white bg-white text-[#09090B] font-semibold"
                        : "border-white/[0.12] bg-[#17171E] text-zinc-300 hover:border-white/30 hover:text-white"
                    }`}
                  >
                    {preset.label}
                  </button>
                );
              })}
            </div>

            <form
              onSubmit={(e) => {
                e.preventDefault();
                const kb = Number(customKbps);
                void applySpeedLimitBps(Number.isFinite(kb) && kb > 0 ? kb * 1024 : 0);
              }}
              className="flex items-center gap-2 pt-1"
            >
              <input
                type="number"
                min={0}
                placeholder="Custom limit in KB/s (0 = unlimited)"
                value={customKbps}
                onChange={(e) => setCustomKbps(e.target.value)}
                className="flex-1 rounded-lg border border-white/[0.10] bg-[#09090C] px-3 py-2 text-zinc-100 outline-none focus:border-white/50"
              />
              <button
                type="submit"
                className="rounded-full bg-white px-4 py-2 font-semibold text-[#09090B] transition hover:bg-zinc-200"
              >
                Apply
              </button>
            </form>
          </div>
        )}

        {activeTab === "completion" && (
          <div className="space-y-3 rounded-2xl border border-white/[0.08] bg-[#111116] p-4">
            <h3 className="text-[13px] font-semibold text-white">
              Options on Completion
            </h3>

            <label className="flex items-center justify-between rounded-xl border border-white/[0.06] bg-[#09090C] px-3.5 py-2.5 text-zinc-200">
              <span>Play completion sound chime</span>
              <input
                type="checkbox"
                checked={playChime}
                onChange={(e) => {
                  const next = e.target.checked;
                  setPlayChime(next);
                  localStorage.setItem("avatarana.sound", String(next));
                }}
                className="h-4 w-4 accent-white"
              />
            </label>

            <label className="flex items-center justify-between rounded-xl border border-white/[0.06] bg-[#09090C] px-3.5 py-2.5 text-zinc-200">
              <span>Open destination folder automatically when done</span>
              <input
                type="checkbox"
                checked={autoOpenFolder}
                onChange={(e) => setAutoOpenFolder(e.target.checked)}
                className="h-4 w-4 accent-white"
              />
            </label>

            <label className="flex items-center justify-between rounded-xl border border-white/[0.06] bg-[#09090C] px-3.5 py-2.5 text-zinc-200">
              <span>Close this mini progress window when finished</span>
              <input
                type="checkbox"
                checked={autoCloseDone}
                onChange={(e) => setAutoCloseDone(e.target.checked)}
                className="h-4 w-4 accent-white"
              />
            </label>
          </div>
        )}
      </div>
    </div>
  );
}
