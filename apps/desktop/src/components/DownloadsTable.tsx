import {
  ArrowDownUp,
  Calendar,
  FileText,
  FolderOpen,
  Globe2,
  Maximize2,
  Pause,
  Play,
  RotateCcw,
  Trash2,
  X,
} from "lucide-react";
import type { Download, DownloadStatus } from "../types";
import {
  extractFileBadge,
  extractHost,
  formatBytes,
  formatEta,
  formatShortDate,
  formatSpeed,
} from "../lib/format";

export type SortKey = "fileName" | "status" | "size" | "source";
export type SortDir = "asc" | "desc";

interface DownloadsTableProps {
  downloads: Download[];
  selectedId: string | null;
  sortKey: SortKey;
  sortDir: SortDir;
  onSort: (key: SortKey) => void;
  onSelect: (download: Download) => void;
  onPause: (id: string) => void;
  onResume: (id: string) => void;
  onRetry: (id: string) => void;
  onCancel: (id: string) => void;
  onRemoveClick: (download: Download) => void;
  onOpenFolder: (id: string) => void;
  onOpenMini: (id: string) => void;
}

const STATUS_BADGE: Record<DownloadStatus, { label: string; classes: string }> = {
  created: {
    label: "Queued",
    classes: "bg-white/[0.05] text-zinc-300 border-white/15",
  },
  queued: {
    label: "Queued",
    classes: "bg-white/[0.06] text-zinc-200 border-white/15",
  },
  preparing: {
    label: "Connecting",
    classes: "bg-white/[0.08] text-white border-white/25",
  },
  downloading: {
    label: "Downloading",
    classes: "bg-white text-[#09090B] border-white font-semibold",
  },
  paused: {
    label: "Paused",
    classes: "bg-amber-500/10 text-amber-300 border-amber-400/30",
  },
  verifying: {
    label: "Finishing",
    classes: "bg-white/[0.10] text-white border-white/30",
  },
  completed: {
    label: "Completed",
    classes: "bg-emerald-500/10 text-emerald-300 border-emerald-400/30",
  },
  retrying: {
    label: "Reconnecting",
    classes: "bg-amber-500/10 text-amber-300 border-amber-400/30",
  },
  failed: {
    label: "Failed",
    classes: "bg-rose-500/10 text-rose-300 border-rose-400/30",
  },
  cancelled: {
    label: "Cancelled",
    classes: "bg-white/[0.04] text-zinc-400 border-white/10",
  },
};

export function DownloadsTable({
  downloads,
  selectedId,
  sortKey,
  onSort,
  onSelect,
  onPause,
  onResume,
  onRetry,
  onCancel,
  onRemoveClick,
  onOpenFolder,
  onOpenMini,
}: DownloadsTableProps) {
  if (downloads.length === 0) {
    return (
      <div className="av-card flex flex-col items-center justify-center py-20 text-center">
        <div className="av-icon-box mb-3.5 h-12 w-12 rounded-2xl text-zinc-200">
          <FileText className="h-5 w-5" />
        </div>
        <p className="text-sm font-semibold text-white">No downloads yet</p>
        <p className="mt-1 text-xs text-zinc-500">
          Press <kbd className="rounded-md bg-white/[0.08] px-1.5 py-0.5 text-[10px] text-zinc-300">Ctrl N</kbd> or click{" "}
          <span className="font-medium text-white">Add download</span> to start a transfer.
        </p>
      </div>
    );
  }

  return (
    <div className="av-card overflow-hidden shadow-[0_12px_36px_rgba(0,0,0,0.35)]">
      <div className="overflow-x-auto">
        <table className="w-full border-collapse text-left text-xs">
          <thead className="sticky top-0 z-10">
            <tr className="border-b border-white/[0.06] bg-[#141418] text-[10.5px] font-semibold uppercase tracking-[0.09em] text-zinc-400">
              <th className="px-5 py-3.5">
                <button
                  type="button"
                  onClick={() => onSort("fileName")}
                  className="inline-flex items-center gap-1.5 transition hover:text-white"
                >
                  <FileText className="h-3.5 w-3.5 text-zinc-500" />
                  File
                  <ArrowDownUp
                    className={`h-3 w-3 ${
                      sortKey === "fileName" ? "text-white" : "opacity-40"
                    }`}
                  />
                </button>
              </th>
              <th className="px-5 py-3.5">
                <button
                  type="button"
                  onClick={() => onSort("status")}
                  className="inline-flex items-center gap-1.5 transition hover:text-white"
                >
                  Progress
                  <ArrowDownUp
                    className={`h-3 w-3 ${
                      sortKey === "status" ? "text-white" : "opacity-40"
                    }`}
                  />
                </button>
              </th>
              <th className="px-5 py-3.5">
                <button
                  type="button"
                  onClick={() => onSort("size")}
                  className="inline-flex items-center gap-1.5 transition hover:text-white"
                >
                  <Calendar className="h-3.5 w-3.5 text-zinc-500" />
                  Added
                  <ArrowDownUp
                    className={`h-3 w-3 ${
                      sortKey === "size" ? "text-white" : "opacity-40"
                    }`}
                  />
                </button>
              </th>
              <th className="px-5 py-3.5">
                <button
                  type="button"
                  onClick={() => onSort("source")}
                  className="inline-flex items-center gap-1.5 transition hover:text-white"
                >
                  <Globe2 className="h-3.5 w-3.5 text-zinc-500" />
                  Website
                  <ArrowDownUp
                    className={`h-3 w-3 ${
                      sortKey === "source" ? "text-white" : "opacity-40"
                    }`}
                  />
                </button>
              </th>
              <th className="px-5 py-3.5 text-right">Actions</th>
            </tr>
          </thead>
          <tbody className="divide-y divide-white/[0.05]">
            {downloads.map((dl) => {
              const badge = extractFileBadge(dl.fileName);
              const statusMeta = STATUS_BADGE[dl.status];
              const pct =
                dl.totalBytes && dl.totalBytes > 0
                  ? Math.min(100, (dl.downloadedBytes / dl.totalBytes) * 100)
                  : dl.status === "completed"
                  ? 100
                  : 0;
              const isActive =
                dl.status === "downloading" ||
                dl.status === "preparing" ||
                dl.status === "verifying" ||
                dl.status === "retrying" ||
                dl.status === "queued";
              const isSelected = selectedId === dl.id;

              return (
                <tr
                  key={dl.id}
                  onClick={() => onSelect(dl)}
                  className={`cursor-pointer transition-colors ${
                    isSelected ? "bg-white/[0.07]" : "hover:bg-white/[0.03]"
                  }`}
                >
                  <td className="px-5 py-3.5">
                    <div className="flex items-center gap-3.5">
                      <div
                        className={`relative flex h-9 w-9 shrink-0 items-center justify-center rounded-xl border text-[9.5px] font-bold tracking-tight ${badge.bg} ${badge.text} ${badge.border}`}
                      >
                        {badge.label}
                      </div>
                      <div className="min-w-0">
                        <div className="max-w-[280px] truncate text-[13px] font-medium text-zinc-100">
                          {dl.fileName ?? "Preparing file…"}
                        </div>
                        <div className="mt-0.5 text-[11px] text-zinc-500">
                          {dl.totalBytes
                            ? formatBytes(dl.totalBytes)
                            : formatBytes(dl.downloadedBytes)}
                        </div>
                      </div>
                    </div>
                  </td>

                  <td className="min-w-[230px] px-5 py-3.5">
                    <div className="flex items-center justify-between gap-2 text-[11px]">
                      <span
                        className={`inline-flex items-center rounded-full border px-2 py-0.5 text-[10px] ${statusMeta.classes}`}
                      >
                        {statusMeta.label}
                      </span>
                      <span className="font-mono text-zinc-400">
                        {dl.status === "downloading"
                          ? `${formatSpeed(dl.speedBps)} · ${formatEta(dl.etaSeconds)}`
                          : dl.totalBytes
                          ? `${pct.toFixed(0)}%`
                          : "—"}
                      </span>
                    </div>
                    <div className="mt-2 h-1.5 w-full overflow-hidden rounded-full bg-white/[0.07]">
                      <div
                        className={`h-full rounded-full transition-all duration-150 ${
                          dl.status === "failed"
                            ? "bg-rose-400"
                            : dl.status === "completed"
                            ? "bg-emerald-400"
                            : "bg-gradient-to-r from-zinc-300 via-white to-white shadow-[0_0_10px_rgba(255,255,255,0.35)]"
                        }`}
                        style={{ width: `${pct}%` }}
                      />
                    </div>
                  </td>

                  <td className="whitespace-nowrap px-5 py-3.5 text-zinc-400">
                    {formatShortDate(dl.createdAt)}
                  </td>

                  <td className="max-w-[180px] truncate px-5 py-3.5 font-medium text-zinc-300">
                    {extractHost(dl.finalUrl ?? dl.sourceUrl)}
                  </td>

                  <td
                    className="whitespace-nowrap px-5 py-3.5 text-right"
                    onClick={(e) => e.stopPropagation()}
                  >
                    <div className="inline-flex items-center gap-1">
                      {isActive && (
                        <button
                          type="button"
                          title="Pause"
                          onClick={() => onPause(dl.id)}
                          className="flex h-8 w-8 items-center justify-center rounded-lg text-zinc-400 transition hover:bg-white/[0.08] hover:text-white"
                        >
                          <Pause className="h-3.5 w-3.5" />
                        </button>
                      )}
                      {dl.status === "paused" && (
                        <button
                          type="button"
                          title="Resume"
                          onClick={() => onResume(dl.id)}
                          className="flex h-8 w-8 items-center justify-center rounded-lg text-white transition hover:bg-white/[0.10]"
                        >
                          <Play className="h-3.5 w-3.5" />
                        </button>
                      )}
                      {(dl.status === "failed" || dl.status === "cancelled") && (
                        <button
                          type="button"
                          title="Retry"
                          onClick={() => onRetry(dl.id)}
                          className="flex h-8 w-8 items-center justify-center rounded-lg text-zinc-200 transition hover:bg-white/[0.08] hover:text-white"
                        >
                          <RotateCcw className="h-3.5 w-3.5" />
                        </button>
                      )}
                      {(isActive || dl.status === "paused") && (
                        <button
                          type="button"
                          title="Cancel"
                          onClick={() => onCancel(dl.id)}
                          className="flex h-8 w-8 items-center justify-center rounded-lg text-zinc-400 transition hover:bg-white/[0.08] hover:text-rose-300"
                        >
                          <X className="h-3.5 w-3.5" />
                        </button>
                      )}
                      {dl.status === "completed" && (
                        <button
                          type="button"
                          title="Show in folder"
                          onClick={() => onOpenFolder(dl.id)}
                          className="flex h-8 w-8 items-center justify-center rounded-lg text-zinc-400 transition hover:bg-white/[0.08] hover:text-white"
                        >
                          <FolderOpen className="h-3.5 w-3.5" />
                        </button>
                      )}
                      <button
                        type="button"
                        title="Open Progress Window"
                        onClick={() => onOpenMini(dl.id)}
                        className="flex h-8 w-8 items-center justify-center rounded-lg text-zinc-400 transition hover:bg-white/[0.08] hover:text-white"
                      >
                        <Maximize2 className="h-3.5 w-3.5" />
                      </button>
                      <button
                        type="button"
                        title="Remove"
                        onClick={() => onRemoveClick(dl)}
                        className="flex h-8 w-8 items-center justify-center rounded-lg text-zinc-500 transition hover:bg-white/[0.08] hover:text-rose-400"
                      >
                        <Trash2 className="h-3.5 w-3.5" />
                      </button>
                    </div>
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
    </div>
  );
}
