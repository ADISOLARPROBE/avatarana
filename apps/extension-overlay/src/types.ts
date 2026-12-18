export type PlaybackState = "playing" | "paused" | "ended" | "ready";
export type MediaElementType = "video" | "audio";

export interface DetectedDomMedia {
  elementKey: string;
  mediaType: MediaElementType;
  sourceUrl: string;
  pageUrl: string;
  title: string;
  thumbnailUrl: string | null;
  durationSeconds: number | null;
  playbackState: PlaybackState;
  isBlob: boolean;
  hasDrmKeys: boolean;
  mimeType: string | null;
}

export interface MediaFormatOption {
  formatId: string;
  label: string;
  mimeType?: string | null;
  codecs?: string | null;
  resolution?: string | null;
  bandwidthBps?: number | null;
  streamUrl: string;
  isAudioOnly: boolean;
}

export interface DetectedMediaItem {
  id: string;
  url: string;
  kind: string;
  mediaType: MediaElementType;
  title: string;
  pageUrl: string;
  thumbnailUrl: string | null;
  durationSeconds: number | null;
  playbackState: PlaybackState;
  mimeType: string | null;
  isBlobOnly: boolean;
  isDrmProtected: boolean;
  detectedAt: number;
  probing?: boolean;
  assetId?: string | null;
  formats?: MediaFormatOption[];
  probeError?: string | null;
}

export interface ActivePanelDownload {
  downloadId: string;
  mediaUrl: string;
  fileName: string | null;
  status: string;
  downloadedBytes: number;
  totalBytes: number | null;
  speedBps: number;
  etaSeconds: number | null;
  outputPath?: string | null;
  errorMessage?: string | null;
}

export function formatDuration(seconds: number | null | undefined): string {
  if (seconds === null || seconds === undefined || !Number.isFinite(seconds) || seconds <= 0) {
    return "";
  }
  const total = Math.floor(seconds);
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  const pad = (n: number) => String(n).padStart(2, "0");
  return h > 0 ? `${h}:${pad(m)}:${pad(s)}` : `${m}:${pad(s)}`;
}

export function formatBytes(bytes: number | null | undefined): string {
  if (!bytes || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB"];
  let val = bytes;
  let i = 0;
  while (val >= 1024 && i + 1 < units.length) {
    val /= 1024;
    i += 1;
  }
  return i === 0 ? `${Math.round(val)} B` : `${val.toFixed(1)} ${units[i]}`;
}

export function formatSpeed(bps: number | null | undefined): string {
  if (!bps || bps <= 0) return "0 B/s";
  return `${formatBytes(bps)}/s`;
}
