import { useState } from "react";
import { Download, Film, Music, Scissors, Search, ShieldAlert, X } from "lucide-react";
import type { MediaAsset } from "../types";

function parseTimecodeSeconds(raw: string): number | null {
  const t = raw.trim();
  if (!t) return null;
  const parts = t.split(":");
  if (parts.length > 3 || parts.some((p) => !/^\d+$/.test(p))) return null;
  const nums = parts.map(Number);
  if (nums.length === 1) return nums[0];
  if (nums.length === 2) return nums[1] < 60 ? nums[0] * 60 + nums[1] : null;
  return nums[1] < 60 && nums[2] < 60
    ? nums[0] * 3600 + nums[1] * 60 + nums[2]
    : null;
}

function formatDuration(secs: number): string {
  const h = Math.floor(secs / 3600);
  const m = Math.floor((secs % 3600) / 60);
  const s = secs % 60;
  if (h > 0) return `${h}h ${m}m ${s}s`;
  if (m > 0) return `${m}m ${s}s`;
  return `${s}s`;
}

export function MediaGrabberView({
  onProbe,
  onDownload,
}: {
  onProbe: (url: string) => Promise<MediaAsset>;
  onDownload: (
    assetId: string,
    formatId?: string,
    clipStart?: string,
    clipEnd?: string
  ) => Promise<string>;
}) {
  const [url, setUrl] = useState("");
  const [probing, setProbing] = useState(false);
  const [downloadingFmt, setDownloadingFmt] = useState<string | null>(null);
  const [currentAsset, setCurrentAsset] = useState<MediaAsset | null>(null);
  const [clipMode, setClipMode] = useState(false);
  const [clipStart, setClipStart] = useState("00:00");
  const [clipEnd, setClipEnd] = useState("00:30");
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const parsedStart = parseTimecodeSeconds(clipStart);
  const parsedEnd = parseTimecodeSeconds(clipEnd);
  const clipValid =
    !clipMode ||
    (parsedStart !== null && parsedEnd !== null && parsedEnd > parsedStart);
  const clipDuration =
    parsedStart !== null && parsedEnd !== null && parsedEnd > parsedStart
      ? parsedEnd - parsedStart
      : null;

  const handleProbe = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!url.trim()) return;
    setError(null);
    setMessage(null);
    setProbing(true);
    try {
      const asset = await onProbe(url.trim());
      setCurrentAsset(asset);
      if (asset.isDrmProtected) {
        setError("This stream uses DRM protection and cannot be downloaded.");
      }
      setUrl("");
    } catch (err: unknown) {
      setError(
        typeof err === "object" && err && "message" in err
          ? String((err as { message: unknown }).message)
          : String(err)
      );
    } finally {
      setProbing(false);
    }
  };

  const handleDownload = async (assetId: string, formatId: string, label: string) => {
    setError(null);
    setMessage(null);
    if (clipMode && !clipValid) {
      setError("Enter valid clip start and end times (end must be greater than start, e.g. 00:10 to 00:45).");
      return;
    }
    setDownloadingFmt(formatId);
    try {
      await onDownload(
        assetId,
        formatId,
        clipMode ? clipStart.trim() : undefined,
        clipMode ? clipEnd.trim() : undefined
      );
      const suffix =
        clipMode && clipDuration !== null
          ? ` · Clip ${clipStart.trim()}–${clipEnd.trim()} (${formatDuration(clipDuration)})`
          : "";
      setMessage(`Started download (${label}${suffix}). Check Downloads for live progress.`);
    } catch (err: unknown) {
      setError(
        typeof err === "object" && err && "message" in err
          ? String((err as { message: unknown }).message)
          : String(err)
      );
    } finally {
      setDownloadingFmt(null);
    }
  };

  const videoFormats =
    currentAsset?.formats.filter(
      (f) =>
        !(
          f.mimeType?.toLowerCase().startsWith("audio/") ||
          f.label.toLowerCase().includes("audio")
        )
    ) ?? [];
  const audioFormats =
    currentAsset?.formats.filter(
      (f) =>
        f.mimeType?.toLowerCase().startsWith("audio/") ||
        f.label.toLowerCase().includes("audio")
    ) ?? [];

  return (
    <div className="space-y-5 text-xs">
      <div className="av-card p-5 shadow-[0_12px_32px_rgba(0,0,0,0.3)]">
        <div className="mb-4 flex items-center gap-3.5">
          <div className="av-icon-box h-10 w-10">
            <Film className="h-5 w-5" />
          </div>
          <div>
            <h2 className="text-sm font-semibold text-white">Stream &amp; Video Grabber</h2>
            <p className="mt-0.5 text-zinc-400">
              Paste a public YouTube, Instagram Reel/Post, direct media, HLS, or DASH URL. Supports full video or custom clip time ranges. No history is saved.
            </p>
          </div>
        </div>

        <form onSubmit={handleProbe} className="flex flex-wrap gap-2.5">
          <div className="relative min-w-[260px] flex-1">
            <Search className="pointer-events-none absolute left-3.5 top-1/2 h-4 w-4 -translate-y-1/2 text-zinc-500" />
            <input
              type="url"
              required
              placeholder="https://www.instagram.com/reel/… or YouTube / direct video URL"
              value={url}
              onChange={(e) => setUrl(e.target.value)}
              className="av-input h-10 w-full pl-10 pr-3"
            />
          </div>
          <button
            type="submit"
            disabled={probing}
            className="av-btn-primary h-10 px-5 text-xs shadow-[0_2px_16px_rgba(255,255,255,0.12)]"
          >
            <Film className="h-4 w-4" />
            {probing ? "Analyzing…" : "Analyze"}
          </button>
        </form>
      </div>

      {error && (
        <div className="rounded-xl border border-rose-500/30 bg-rose-500/10 px-4 py-3 text-rose-200">
          {error}
        </div>
      )}
      {message && (
        <div className="rounded-xl border border-emerald-400/30 bg-emerald-500/10 px-4 py-3 text-emerald-200">
          {message}
        </div>
      )}

      {currentAsset ? (
        <div className="space-y-4 rounded-2xl border border-white/[0.09] bg-[#111115] p-5 shadow-[0_12px_32px_rgba(0,0,0,0.35)]">
          <div className="flex items-start justify-between gap-4 border-b border-white/[0.06] pb-4">
            <div className="min-w-0">
              <div className="flex items-center gap-2">
                <span className="rounded-md border border-white/15 bg-white/[0.07] px-2 py-0.5 text-[10px] font-semibold uppercase tracking-wider text-white">
                  {currentAsset.protocol}
                </span>
                <h3 className="truncate text-sm font-semibold text-white">
                  {currentAsset.title || "Ready to Download"}
                </h3>
              </div>
            </div>

            <div className="flex items-center gap-2">
              {currentAsset.isDrmProtected && (
                <span className="inline-flex items-center gap-1 rounded-full border border-rose-500/40 bg-rose-500/15 px-2.5 py-1 text-[10.5px] font-medium text-rose-300">
                  <ShieldAlert className="h-3 w-3" /> Protected Stream
                </span>
              )}
              <button
                type="button"
                onClick={() => {
                  setCurrentAsset(null);
                  setMessage(null);
                  setError(null);
                }}
                title="Clear result"
                className="rounded-lg border border-white/[0.08] bg-[#17171D] p-1.5 text-zinc-400 transition hover:text-white"
              >
                <X className="h-3.5 w-3.5" />
              </button>
            </div>
          </div>

          {!currentAsset.isDrmProtected && (
            <div className="space-y-4">
              {/* Full Video vs. Clip Time-Range Selection */}
              <div className="space-y-3 rounded-xl border border-white/[0.07] bg-[#09090C] p-3.5">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex items-center gap-2 text-zinc-200">
                    <Scissors className="h-3.5 w-3.5 text-zinc-400" />
                    <span className="font-medium">Download Range</span>
                  </div>
                  <div className="inline-flex rounded-lg border border-white/[0.09] bg-[#131317] p-0.5 text-[11px]">
                    <button
                      type="button"
                      onClick={() => setClipMode(false)}
                      className={`rounded-md px-3 py-1 font-medium transition ${
                        !clipMode
                          ? "bg-white text-[#09090B]"
                          : "text-zinc-400 hover:text-white"
                      }`}
                    >
                      Full Video
                    </button>
                    <button
                      type="button"
                      onClick={() => setClipMode(true)}
                      className={`rounded-md px-3 py-1 font-medium transition ${
                        clipMode
                          ? "bg-white text-[#09090B]"
                          : "text-zinc-400 hover:text-white"
                      }`}
                    >
                      Clip Range
                    </button>
                  </div>
                </div>

                {clipMode && (
                  <div className="flex flex-wrap items-end gap-3 pt-1">
                    <div>
                      <label className="mb-1 block text-[10px] uppercase tracking-wider text-zinc-500">
                        Start (MM:SS or HH:MM:SS)
                      </label>
                      <input
                        type="text"
                        placeholder="00:00"
                        value={clipStart}
                        onChange={(e) => setClipStart(e.target.value)}
                        className="av-input h-9 w-32 px-3 font-mono text-xs"
                      />
                    </div>
                    <div>
                      <label className="mb-1 block text-[10px] uppercase tracking-wider text-zinc-500">
                        End (MM:SS or HH:MM:SS)
                      </label>
                      <input
                        type="text"
                        placeholder="00:30"
                        value={clipEnd}
                        onChange={(e) => setClipEnd(e.target.value)}
                        className="av-input h-9 w-32 px-3 font-mono text-xs"
                      />
                    </div>
                    <div className="pb-2 text-[11px]">
                      {clipValid && clipDuration !== null ? (
                        <span className="text-emerald-300">
                          Selected clip: <strong>{formatDuration(clipDuration)}</strong> (requires ffmpeg)
                        </span>
                      ) : (
                        <span className="text-rose-300">
                          End time must be after start time
                        </span>
                      )}
                    </div>
                  </div>
                )}
              </div>

              {videoFormats.length > 0 && (
                <div className="space-y-2">
                  <div className="text-[11px] font-medium text-zinc-400">
                    Video Qualities
                  </div>
                  <div className="flex flex-wrap gap-2">
                    {videoFormats.map((fmt) => (
                      <button
                        key={fmt.formatId}
                        type="button"
                        disabled={downloadingFmt !== null}
                        onClick={() =>
                          void handleDownload(currentAsset.id, fmt.formatId, fmt.label)
                        }
                        className="inline-flex items-center gap-2 rounded-xl border border-white/[0.12] bg-[#17171D] px-4 py-2 font-medium text-zinc-100 transition hover:border-white/40 hover:bg-white/[0.09] disabled:opacity-50"
                      >
                        <Download className="h-3.5 w-3.5 text-white" />
                        <span>{fmt.label}</span>
                      </button>
                    ))}
                  </div>
                </div>
              )}

              {audioFormats.length > 0 && (
                <div className="space-y-2">
                  <div className="text-[11px] font-medium text-zinc-400">
                    Audio Only
                  </div>
                  <div className="flex flex-wrap gap-2">
                    {audioFormats.map((fmt) => (
                      <button
                        key={fmt.formatId}
                        type="button"
                        disabled={downloadingFmt !== null}
                        onClick={() =>
                          void handleDownload(currentAsset.id, fmt.formatId, fmt.label)
                        }
                        className="inline-flex items-center gap-2 rounded-xl border border-white/[0.10] bg-[#15151A] px-4 py-2 font-medium text-zinc-200 transition hover:border-white/35 hover:bg-white/[0.08] disabled:opacity-50"
                      >
                        <Music className="h-3.5 w-3.5 text-zinc-300" />
                        <span>{fmt.label}</span>
                      </button>
                    ))}
                  </div>
                </div>
              )}
            </div>
          )}
        </div>
      ) : (
        <div className="av-card flex flex-col items-center justify-center py-20 text-center">
          <div className="av-icon-box mb-3.5 h-12 w-12 rounded-2xl text-zinc-200">
            <Film className="h-5 w-5" />
          </div>
          <p className="text-sm font-semibold text-white">
            Ready to grab video or audio
          </p>
          <p className="mt-1 max-w-md text-xs text-zinc-500">
            Paste a link above or play any video in your connected browser and click the floating Download button.
          </p>
        </div>
      )}
    </div>
  );
}
