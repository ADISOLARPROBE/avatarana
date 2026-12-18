import {
  Check,
  Copy,
  FolderOpen,
  Pause,
  Play,
  RotateCcw,
  ShieldCheck,
  X,
} from "lucide-react";
import { useState } from "react";
import type { DownloadDetail } from "../types";
import { extractHost, formatBytes, formatEta, formatSpeed } from "../lib/format";

interface InspectorDrawerProps {
  detail: DownloadDetail | null;
  onClose: () => void;
  onPause: (id: string) => void;
  onResume: (id: string) => void;
  onRetry: (id: string) => void;
  onOpenFolder: (id: string) => void;
}

export function InspectorDrawer({
  detail,
  onClose,
  onPause,
  onResume,
  onRetry,
  onOpenFolder,
}: InspectorDrawerProps) {
  const [copiedHash, setCopiedHash] = useState(false);
  const [copiedUrl, setCopiedUrl] = useState(false);

  if (!detail) return null;
  const { download: dl, segments, checksum } = detail;

  const pct =
    dl.totalBytes && dl.totalBytes > 0
      ? Math.min(100, (dl.downloadedBytes / dl.totalBytes) * 100)
      : dl.status === "completed"
      ? 100
      : 0;

  const handleCopyHash = async (val: string) => {
    await navigator.clipboard.writeText(val);
    setCopiedHash(true);
    setTimeout(() => setCopiedHash(false), 1500);
  };

  const handleCopyUrl = async () => {
    await navigator.clipboard.writeText(dl.sourceUrl);
    setCopiedUrl(true);
    setTimeout(() => setCopiedUrl(false), 1500);
  };

  return (
    <aside className="fixed inset-y-0 right-0 z-40 flex w-full max-w-md flex-col border-l border-white/[0.08] bg-[#0B0B0E]/95 shadow-2xl backdrop-blur-md">
      <div className="flex shrink-0 items-center justify-between border-b border-white/[0.07] px-5 py-4">
        <div className="min-w-0 pr-3">
          <h3 className="truncate text-sm font-semibold text-white">
            {dl.fileName ?? "File Details"}
          </h3>
          <p className="mt-0.5 text-xs text-zinc-400">
            <span className="capitalize text-zinc-200">{dl.status}</span>
            {dl.status === "downloading" &&
              ` · ${formatSpeed(dl.speedBps)} · ${formatEta(dl.etaSeconds)} left`}
          </p>
        </div>
        <button
          type="button"
          onClick={onClose}
          className="rounded-lg p-1.5 text-zinc-400 transition hover:bg-white/[0.07] hover:text-white"
        >
          <X className="h-4 w-4" />
        </button>
      </div>

      <div className="min-h-0 flex-1 space-y-4 overflow-y-auto overscroll-contain p-5 text-xs">
        {/* Primary Progress Card */}
        <div className="space-y-2.5 rounded-xl border border-white/[0.08] bg-[#121216] p-4">
          <div className="flex items-baseline justify-between">
            <span className="text-lg font-semibold text-white">
              {pct.toFixed(1)}%
            </span>
            <span className="font-mono text-[11px] text-zinc-400">
              {formatBytes(dl.downloadedBytes)}
              {dl.totalBytes !== null ? ` / ${formatBytes(dl.totalBytes)}` : ""}
            </span>
          </div>
          <div className="h-2 overflow-hidden rounded-full bg-white/[0.08]">
            <div
              className={`h-full rounded-full transition-all ${
                dl.status === "completed"
                  ? "bg-emerald-400"
                  : dl.status === "failed"
                  ? "bg-rose-400"
                  : "bg-white"
              }`}
              style={{ width: `${pct}%` }}
            />
          </div>

          <div className="flex flex-wrap gap-2 pt-1.5">
            {(dl.status === "downloading" ||
              dl.status === "preparing" ||
              dl.status === "queued") && (
              <button
                type="button"
                onClick={() => onPause(dl.id)}
                className="inline-flex items-center gap-1.5 rounded-full border border-white/[0.12] bg-[#18181E] px-3.5 py-1.5 font-medium text-zinc-200 transition hover:border-white/30"
              >
                <Pause className="h-3.5 w-3.5" /> Pause
              </button>
            )}
            {dl.status === "paused" && (
              <button
                type="button"
                onClick={() => onResume(dl.id)}
                className="inline-flex items-center gap-1.5 rounded-full bg-white px-4 py-1.5 font-semibold text-[#09090B] transition hover:bg-zinc-200"
              >
                <Play className="h-3.5 w-3.5" /> Resume
              </button>
            )}
            {(dl.status === "failed" || dl.status === "cancelled") && (
              <button
                type="button"
                onClick={() => onRetry(dl.id)}
                className="inline-flex items-center gap-1.5 rounded-full bg-white px-4 py-1.5 font-semibold text-[#09090B] transition hover:bg-zinc-200"
              >
                <RotateCcw className="h-3.5 w-3.5" /> Retry
              </button>
            )}
            {dl.status === "completed" && (
              <button
                type="button"
                onClick={() => onOpenFolder(dl.id)}
                className="inline-flex items-center gap-1.5 rounded-full bg-white px-4 py-1.5 font-semibold text-[#09090B] transition hover:bg-zinc-200"
              >
                <FolderOpen className="h-3.5 w-3.5" /> Show in Folder
              </button>
            )}
            <button
              type="button"
              onClick={() => void handleCopyUrl()}
              className="inline-flex items-center gap-1.5 rounded-full border border-white/[0.10] bg-[#18181E] px-3.5 py-1.5 font-medium text-zinc-300 transition hover:border-white/25 hover:text-white"
            >
              {copiedUrl ? (
                <Check className="h-3.5 w-3.5 text-emerald-300" />
              ) : (
                <Copy className="h-3.5 w-3.5" />
              )}
              {copiedUrl ? "Copied Link" : "Copy Link"}
            </button>
          </div>
        </div>

        {dl.errorMessage && (
          <div className="rounded-xl border border-rose-500/30 bg-rose-500/10 p-3.5 text-rose-200">
            <div className="font-semibold">Transfer Interrupted</div>
            <div className="mt-1 break-words text-[11px] text-rose-200/90">
              {dl.errorMessage}
            </div>
          </div>
        )}

        {/* Clean User-Relevant Summary */}
        <div className="space-y-3 rounded-xl border border-white/[0.07] bg-[#121216] p-4">
          <InfoRow label="Website" value={extractHost(dl.finalUrl ?? dl.sourceUrl)} />
          <InfoRow label="Save Location" value={dl.outputPath ?? dl.outputDir} mono />
          {(dl.averageSpeedBps || dl.peakSpeedBps || dl.diskWriteBps) ? (
            <InfoRow
              label="Transfer Telemetry"
              value={`Avg ${formatSpeed(dl.averageSpeedBps ?? 0)} · Peak ${formatSpeed(
                dl.peakSpeedBps ?? 0
              )}${dl.diskWriteBps ? ` · Disk ${formatSpeed(dl.diskWriteBps)}` : ""}`}
            />
          ) : null}
          {dl.probeLatencyMs !== undefined && dl.probeLatencyMs !== null && (
            <InfoRow label="Server Latency" value={`${dl.probeLatencyMs} ms`} />
          )}
          <InfoRow
            label="Pause & Resume"
            value={dl.acceptRanges ? "Supported" : "Single connection"}
          />
        </div>

        {checksum?.actualValue && (
          <div className="space-y-2 rounded-xl border border-white/[0.07] bg-[#121216] p-4">
            <div className="flex items-center justify-between">
              <span className="inline-flex items-center gap-1.5 text-[11px] font-medium text-zinc-300">
                <ShieldCheck className="h-3.5 w-3.5 text-emerald-400" />
                Integrity Check (SHA-256)
              </span>
              <span className="rounded-full border border-emerald-400/30 bg-emerald-500/10 px-2 py-0.5 text-[10px] font-medium text-emerald-300">
                {checksum.verified ? "Verified" : "Checked"}
              </span>
            </div>
            <div className="flex items-center justify-between gap-2 rounded-lg border border-white/[0.06] bg-[#09090C] px-2.5 py-2 font-mono text-[11px] text-zinc-300">
              <span className="truncate">{checksum.actualValue}</span>
              <button
                type="button"
                onClick={() => void handleCopyHash(checksum.actualValue!)}
                className="shrink-0 text-zinc-400 hover:text-white"
                title="Copy SHA-256"
              >
                {copiedHash ? (
                  <Check className="h-3.5 w-3.5 text-white" />
                ) : (
                  <Copy className="h-3.5 w-3.5" />
                )}
              </button>
            </div>
          </div>
        )}

        {segments.length > 0 && (
          <div className="space-y-2.5 rounded-xl border border-white/[0.07] bg-[#121216] p-4">
            <div className="flex items-center justify-between">
              <span className="text-[11px] font-medium text-zinc-300">
                Parallel Connections
              </span>
              <span className="text-[11px] text-zinc-500">
                {segments.length} {segments.length === 1 ? "stream" : "streams"}
              </span>
            </div>
            <div className="space-y-2">
              {segments.map((seg) => {
                const len =
                  seg.endByte !== null ? seg.endByte - seg.startByte + 1 : null;
                const segPct =
                  len && len > 0
                    ? Math.min(100, (seg.downloadedBytes / len) * 100)
                    : seg.status === "completed"
                    ? 100
                    : 0;
                return (
                  <div key={seg.id} className="space-y-1">
                    <div className="flex items-center justify-between text-[11px]">
                      <span className="text-zinc-400">
                        Connection {seg.segmentIndex + 1}
                      </span>
                      <span className="font-mono text-zinc-400">
                        {formatBytes(seg.downloadedBytes)}
                      </span>
                    </div>
                    <div className="h-1.5 overflow-hidden rounded-full bg-white/[0.07]">
                      <div
                        className={`h-full rounded-full ${
                          seg.status === "completed"
                            ? "bg-emerald-400"
                            : seg.status === "failed"
                            ? "bg-rose-400"
                            : "bg-white"
                        }`}
                        style={{ width: `${segPct}%` }}
                      />
                    </div>
                  </div>
                );
              })}
            </div>
          </div>
        )}
      </div>
    </aside>
  );
}

function InfoRow({
  label,
  value,
  mono,
}: {
  label: string;
  value: string;
  mono?: boolean;
}) {
  return (
    <div className="flex flex-col gap-0.5">
      <span className="text-[10.5px] text-zinc-500">{label}</span>
      <span
        className={`break-all text-zinc-200 ${mono ? "font-mono text-[11px]" : ""}`}
      >
        {value}
      </span>
    </div>
  );
}
