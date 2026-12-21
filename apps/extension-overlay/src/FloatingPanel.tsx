import { useEffect, useMemo, useState } from "react";
import {
  AlertTriangle,
  CheckCircle2,
  ChevronDown,
  Download,
  Film,
  Headphones,
  Loader2,
  RefreshCw,
  Scissors,
  ShieldAlert,
  X,
} from "lucide-react";
import { isDownloadableHttpUrl } from "./mediaDetector";
import {
  formatBytes,
  formatDuration,
  formatSpeed,
  type ActivePanelDownload,
  type DetectedMediaItem,
  type MediaFormatOption,
} from "./types";

function parseTimecodeSeconds(raw: string): number | null {
  const t = raw.trim();
  if (!t) return null;
  const parts = t.split(":");
  if (parts.length > 3 || parts.some((p) => !/^\d+$/.test(p))) return null;
  const nums = parts.map(Number);
  if (nums.length === 1) return nums[0];
  if (nums.length === 2) return nums[1] < 60 ? nums[0] * 60 + nums[1] : null;
  return nums[1] < 60 && nums[2] < 60 ? nums[0] * 3600 + nums[1] * 60 + nums[2] : null;
}

function formatTimestamp(totalSeconds: number): string {
  const s = Math.max(0, Math.floor(totalSeconds));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const rem = s % 60;
  const pad = (n: number) => String(n).padStart(2, "0");
  return h > 0 ? `${h}:${pad(m)}:${pad(rem)}` : `${pad(m)}:${pad(rem)}`;
}

function parseUrlStartTimestamp(urlRaw: string): number | null {
  try {
    const u = new URL(urlRaw);
    const t = u.searchParams.get("t") || u.searchParams.get("start");
    if (!t) return null;
    if (/^\d+$/.test(t)) return Number(t);
    const m = t.match(/^(?:(\d+)h)?(?:(\d+)m)?(?:(\d+)s)?$/i);
    if (!m) return null;
    const secs =
      (Number(m[1] || 0) * 3600) +
      (Number(m[2] || 0) * 60) +
      Number(m[3] || 0);
    return secs > 0 ? secs : null;
  } catch {
    return null;
  }
}

export interface FloatingPanelProps {
  hostname: string;
  items: DetectedMediaItem[];
  downloadsByUrl: Record<string, ActivePanelDownload>;
  initialExpanded?: boolean;
  onProbeFormats: (item: DetectedMediaItem) => void;
  onDownload: (
    item: DetectedMediaItem,
    format: MediaFormatOption | null,
    audioOnly: boolean,
    clipStart?: string,
    clipEnd?: string
  ) => void;
  onGetCurrentTime?: () => number | null;
  onDismiss: () => void;
  onDisableSite: (hostname: string) => void;
}

export function FloatingPanel({
  hostname,
  items,
  downloadsByUrl,
  initialExpanded = false,
  onProbeFormats,
  onDownload,
  onGetCurrentTime,
  onDismiss,
  onDisableSite,
}: FloatingPanelProps) {
  const [expanded, setExpanded] = useState(initialExpanded);
  const [selectedId, setSelectedId] = useState<string | null>(items[0]?.id ?? null);
  const [audioOnly, setAudioOnly] = useState(false);
  const [clipEnabled, setClipEnabled] = useState(false);
  const [clipStart, setClipStart] = useState("00:00");
  const [clipEnd, setClipEnd] = useState("00:30");
  const [selectedFormatByItem, setSelectedFormatByItem] = useState<Record<string, string>>({});

  const parsedStart = parseTimecodeSeconds(clipStart);
  const parsedEnd = parseTimecodeSeconds(clipEnd);
  const clipValid =
    !clipEnabled ||
    (parsedStart !== null && parsedEnd !== null && parsedEnd > parsedStart);
  const clipDurationSecs =
    parsedStart !== null && parsedEnd !== null && parsedEnd > parsedStart
      ? parsedEnd - parsedStart
      : null;

  const isInstagram = /(^|\.)instagram\.com$/i.test(hostname);

  useEffect(() => {
    const startFromUrl = parseUrlStartTimestamp(window.location.href);
    if (startFromUrl !== null) {
      setClipStart(formatTimestamp(startFromUrl));
      setClipEnd(formatTimestamp(startFromUrl + 30));
    }
  }, [hostname]);

  useEffect(() => {
    if (items.length === 0) {
      setSelectedId(null);
      return;
    }
    if (!selectedId || !items.some((i) => i.id === selectedId)) {
      const activeFirst = items.find((i) => i.playbackState === "playing") ?? items[0];
      setSelectedId(activeFirst.id);
    }
  }, [items, selectedId]);

  const activeItem = useMemo(
    () => items.find((i) => i.id === selectedId) ?? items[0] ?? null,
    [items, selectedId]
  );

  // Inspect formats on explicit expand (falls back to pageUrl for MSE/YouTube players).
  useEffect(() => {
    if (!expanded || !activeItem) return;
    const targetUrl = activeItem.isBlobOnly ? activeItem.pageUrl : activeItem.url;
    if (
      !activeItem.probing &&
      !activeItem.assetId &&
      !activeItem.probeError &&
      !activeItem.isDrmProtected &&
      isDownloadableHttpUrl(targetUrl)
    ) {
      onProbeFormats(activeItem);
    }
  }, [expanded, activeItem, onProbeFormats]);

  const allFormats = activeItem?.formats ?? [];
  const audioFormats = useMemo(
    () => allFormats.filter((f) => f.isAudioOnly),
    [allFormats]
  );
  const canSelectAudioOnly =
    audioFormats.length > 0 || activeItem?.mediaType === "audio";

  useEffect(() => {
    if (!canSelectAudioOnly && audioOnly) {
      setAudioOnly(false);
    }
  }, [canSelectAudioOnly, audioOnly]);

  const visibleFormats = useMemo(() => {
    if (audioOnly && audioFormats.length > 0) return audioFormats;
    return allFormats;
  }, [allFormats, audioFormats, audioOnly]);

  const chosenFormatId = activeItem
    ? selectedFormatByItem[activeItem.id] ?? visibleFormats[0]?.formatId ?? ""
    : "";
  const chosenFormat =
    visibleFormats.find((f) => f.formatId === chosenFormatId) ?? visibleFormats[0] ?? null;

  if (!activeItem) return null;

  const isPlaying = items.some((i) => i.playbackState === "playing");
  const activeJob = downloadsByUrl[activeItem.url] ?? null;
  const pct =
    activeJob && activeJob.totalBytes && activeJob.totalBytes > 0
      ? Math.min(100, Math.round((activeJob.downloadedBytes / activeJob.totalBytes) * 100))
      : activeJob?.status === "completed"
        ? 100
        : null;

  const hasProbedFormats = Boolean(activeItem.assetId && allFormats.length > 0);
  const canDownload =
    !activeItem.isDrmProtected &&
    (hasProbedFormats || (!activeItem.isBlobOnly && isDownloadableHttpUrl(activeItem.url)));

  const safeThumb =
    activeItem.thumbnailUrl && isDownloadableHttpUrl(activeItem.thumbnailUrl)
      ? activeItem.thumbnailUrl
      : null;

  if (!expanded) {
    return (
      <div className="av-shell" data-testid="avatarana-floating-pill">
        <button
          type="button"
          className="av-pill"
          onClick={() => setExpanded(true)}
          aria-label="Open Avatarana download panel"
        >
          <span className={isPlaying ? "av-dot" : "av-dot idle"} />
          <Download size={12} />
          <span>
            {items.length > 1 ? `Download (${items.length})` : "Download"}
          </span>
        </button>
      </div>
    );
  }

  return (
    <div className="av-shell" data-testid="avatarana-floating-panel">
      <div className="av-card">
        <div className="av-header">
          <div className="av-brand">
            <span className={isPlaying ? "av-dot" : "av-dot idle"} />
            <span>AVATARANA</span>
          </div>
          <div className="av-header-actions">
            <button
              type="button"
              className="av-icon-btn"
              onClick={() => setExpanded(false)}
              title="Minimize panel"
              aria-label="Minimize panel"
            >
              <ChevronDown size={14} />
            </button>
            <button
              type="button"
              className="av-icon-btn"
              onClick={onDismiss}
              title="Dismiss panel for this page"
              aria-label="Dismiss panel"
            >
              <X size={14} />
            </button>
          </div>
        </div>

        {items.length > 1 && (
          <div className="av-tabs" role="tablist" aria-label="Detected media sources">
            {items.map((item, idx) => (
              <button
                key={item.id}
                type="button"
                role="tab"
                aria-selected={item.id === activeItem.id}
                className={item.id === activeItem.id ? "av-tab active" : "av-tab"}
                onClick={() => setSelectedId(item.id)}
                title={item.title}
              >
                <span className={item.playbackState === "playing" ? "av-dot" : "av-dot idle"} />
                <span>
                  #{idx + 1} {item.kind}
                </span>
              </button>
            ))}
          </div>
        )}

        <div className="av-body">
          <div className="av-meta">
            {safeThumb ? (
              <img src={safeThumb} alt="" className="av-thumb" />
            ) : (
              <div className="av-thumb">
                {activeItem.mediaType === "audio" ? <Headphones size={18} /> : <Film size={18} />}
              </div>
            )}
            <div className="av-meta-text">
              <div className="av-title" title={activeItem.title}>
                {activeItem.title}
              </div>
              <div className="av-sub">
                <span className="av-badge">{activeItem.kind}</span>
                <span>{activeItem.playbackState}</span>
                {activeItem.durationSeconds ? (
                  <span>· {formatDuration(activeItem.durationSeconds)}</span>
                ) : null}
              </div>
            </div>
          </div>

          {activeItem.isDrmProtected && (
            <div className="av-warn" role="alert">
              <ShieldAlert size={13} style={{ verticalAlign: "text-bottom", marginRight: 5 }} />
              DRM or stream encryption detected. Avatarana does not bypass DRM or protected media.
            </div>
          )}

          {!activeItem.isDrmProtected &&
            activeItem.isBlobOnly &&
            !activeItem.probing &&
            allFormats.length === 0 &&
            !activeItem.probeError && (
              <div className="av-info">
                <AlertTriangle size={13} style={{ verticalAlign: "text-bottom", marginRight: 5 }} />
                MediaSource (blob) stream active. Click Re-inspect or ensure yt-dlp + ffmpeg are installed in Power Tools.
              </div>
            )}

          {activeItem.probeError && !activeItem.isDrmProtected && (
            <div className="av-warn">{activeItem.probeError}</div>
          )}

          {!activeItem.isDrmProtected && (!activeItem.isBlobOnly || hasProbedFormats || activeItem.probing) && (
            <div className="av-controls-row">
              <select
                className="av-select"
                aria-label="Select media format or quality"
                value={chosenFormatId}
                onChange={(e) =>
                  setSelectedFormatByItem((prev) => ({
                    ...prev,
                    [activeItem.id]: e.target.value,
                  }))
                }
                disabled={activeItem.probing}
              >
                {activeItem.probing ? (
                  <option value="">Inspecting available qualities…</option>
                ) : visibleFormats.length > 0 ? (
                  visibleFormats.map((fmt) => (
                    <option key={fmt.formatId} value={fmt.formatId}>
                      {fmt.label}
                      {fmt.codecs ? ` · ${fmt.codecs}` : ""}
                    </option>
                  ))
                ) : (
                  <option value="default">
                    {activeItem.kind} · Source Quality
                  </option>
                )}
              </select>

              <button
                type="button"
                className={audioOnly ? "av-audio-toggle active" : "av-audio-toggle"}
                disabled={!canSelectAudioOnly}
                onClick={() => setAudioOnly((v) => !v)}
                title={
                  canSelectAudioOnly
                    ? "Toggle audio-only formats"
                    : "Source does not declare a separate audio-only track"
                }
              >
                <Headphones size={12} />
                Audio
              </button>

              <button
                type="button"
                className="av-icon-btn"
                onClick={() => onProbeFormats(activeItem)}
                title="Re-inspect media formats"
                aria-label="Re-inspect media formats"
              >
                <RefreshCw size={13} />
              </button>
            </div>
          )}

          {!activeItem.isDrmProtected && (
            <div style={{ marginTop: 8, marginBottom: 8 }}>
              <button
                type="button"
                className={clipEnabled ? "av-audio-toggle active" : "av-audio-toggle"}
                onClick={() => setClipEnabled((v) => !v)}
                style={{ width: "100%", justifyContent: "center" }}
              >
                <Scissors size={12} />
                {clipEnabled ? "Clip part active (MM:SS)" : "Select video part (Start / End)"}
              </button>
              {clipEnabled && (
                <div style={{ marginTop: 6 }}>
                  <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
                    <input
                      type="text"
                      value={clipStart}
                      onChange={(e) => setClipStart(e.target.value)}
                      placeholder="00:00"
                      aria-label="Clip start time"
                      className="av-select"
                      style={{ width: "45%", textAlign: "center", fontFamily: "monospace" }}
                    />
                    <span style={{ color: "#71717a", fontSize: 11 }}>to</span>
                    <input
                      type="text"
                      value={clipEnd}
                      onChange={(e) => setClipEnd(e.target.value)}
                      placeholder="00:30"
                      aria-label="Clip end time"
                      className="av-select"
                      style={{ width: "45%", textAlign: "center", fontFamily: "monospace" }}
                    />
                  </div>
                  {onGetCurrentTime && (
                    <div style={{ display: "flex", gap: 6, marginTop: 5 }}>
                      <button
                        type="button"
                        className="av-audio-toggle"
                        style={{ flex: 1, justifyContent: "center", fontSize: 10, padding: "4px 6px" }}
                        onClick={() => {
                          const now = onGetCurrentTime();
                          if (now !== null) {
                            setClipStart(formatTimestamp(now));
                            if (parsedEnd === null || parsedEnd <= now) {
                              setClipEnd(formatTimestamp(now + 30));
                            }
                          }
                        }}
                      >
                        Set Start (Now)
                      </button>
                      <button
                        type="button"
                        className="av-audio-toggle"
                        style={{ flex: 1, justifyContent: "center", fontSize: 10, padding: "4px 6px" }}
                        onClick={() => {
                          const now = onGetCurrentTime();
                          if (now !== null) {
                            setClipEnd(formatTimestamp(now));
                          }
                        }}
                      >
                        Set End (Now)
                      </button>
                    </div>
                  )}
                  {clipDurationSecs !== null && (
                    <div style={{ fontSize: 10, color: "#a1a1aa", marginTop: 4 }}>
                      Selected length: {formatDuration(clipDurationSecs)}
                    </div>
                  )}
                </div>
              )}
              {clipEnabled && !clipValid && (
                <div style={{ fontSize: 10, color: "#fda4af", marginTop: 4 }}>
                  End time must be after start time (e.g. 00:10 to 00:45).
                </div>
              )}
            </div>
          )}

          {isInstagram && !activeItem.isDrmProtected && (
            <div className="av-info" style={{ marginBottom: 8 }}>
              Instagram public Reel / post detected. Click Download to save via Avatarana.
            </div>
          )}

          <button
            type="button"
            className="av-primary-btn"
            disabled={!canDownload || !clipValid || Boolean(activeItem.probing)}
            onClick={() =>
              onDownload(
                activeItem,
                chosenFormat,
                audioOnly,
                clipEnabled ? clipStart.trim() : undefined,
                clipEnabled ? clipEnd.trim() : undefined
              )
            }
          >
            {activeItem.probing ? (
              <>
                <Loader2 size={14} />
                Inspecting Stream…
              </>
            ) : (
              <>
                <Download size={14} />
                {clipEnabled
                  ? `Download Clip (${clipStart}–${clipEnd})`
                  : audioOnly
                    ? "Download Audio Only"
                    : "Download via Avatarana"}
              </>
            )}
          </button>

          {activeJob && (
            <div className="av-progress-box" data-testid="avatarana-download-progress">
              <div className="av-progress-top">
                <span>
                  {activeJob.status === "completed" ? (
                    <>
                      <CheckCircle2
                        size={12}
                        style={{ verticalAlign: "text-bottom", marginRight: 4, color: "#22c55e" }}
                      />
                      Saved
                    </>
                  ) : activeJob.status === "failed" ? (
                    "Failed"
                  ) : (
                    `${activeJob.status} · ${formatSpeed(activeJob.speedBps)}`
                  )}
                </span>
                <span>
                  {formatBytes(activeJob.downloadedBytes)}
                  {activeJob.totalBytes ? ` / ${formatBytes(activeJob.totalBytes)}` : ""}
                  {pct !== null ? ` (${pct}%)` : ""}
                </span>
              </div>
              <div className="av-bar-track">
                <div
                  className="av-bar-fill"
                  style={{ width: `${pct ?? (activeJob.status === "completed" ? 100 : 18)}%` }}
                />
              </div>
              {activeJob.outputPath && (
                <div style={{ fontSize: 10, color: "#a1a1aa", wordBreak: "break-all" }}>
                  {activeJob.outputPath}
                </div>
              )}
              {activeJob.errorMessage && (
                <div style={{ fontSize: 10, color: "#fda4af" }}>{activeJob.errorMessage}</div>
              )}
            </div>
          )}
        </div>

        <div className="av-footer">
          <span>{hostname || "local page"}</span>
          <button
            type="button"
            className="av-link-btn"
            onClick={() => onDisableSite(hostname)}
          >
            Disable on this site
          </button>
        </div>
      </div>
    </div>
  );
}
