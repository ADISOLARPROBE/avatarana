import { useState } from "react";
import {
  CheckSquare,
  Download,
  Film,
  FolderOpen,
  Image as ImageIcon,
  Instagram,
  Music,
  Scissors,
  Search,
  ShieldAlert,
  Square,
  X,
} from "lucide-react";
import { api } from "../lib/tauri";
import type { InstagramMediaItem, MediaAsset } from "../types";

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

      <InstagramDownloaderSection />
    </div>
  );
}

function InstagramDownloaderSection() {
  const [rawUrls, setRawUrls] = useState("");
  const [destDir, setDestDir] = useState("");
  const [inspecting, setInspecting] = useState(false);
  const [queuing, setQueuing] = useState(false);
  const [items, setItems] = useState<InstagramMediaItem[]>([]);
  const [selected, setSelected] = useState<Record<string, boolean>>({});
  const [igError, setIgError] = useState<string | null>(null);
  const [igMsg, setIgMsg] = useState<string | null>(null);

  const itemKey = (it: InstagramMediaItem, idx: number) => `${it.id}-${idx}`;

  const handleInspect = async (e: React.FormEvent) => {
    e.preventDefault();
    const urls = rawUrls
      .split(/\r?\n/)
      .map((s) => s.trim())
      .filter((s) => s.length > 0);
    if (urls.length === 0) return;

    setIgError(null);
    setIgMsg(null);
    setInspecting(true);
    try {
      const collected: InstagramMediaItem[] = [];
      const errors: string[] = [];
      for (const u of urls) {
        try {
          const found = await api.inspectInstagramUrl(u);
          collected.push(...found);
        } catch (err: unknown) {
          const msg =
            typeof err === "object" && err && "message" in err
              ? String((err as { message: unknown }).message)
              : String(err);
          errors.push(`${u}: ${msg}`);
        }
      }
      setItems(collected);
      const sel: Record<string, boolean> = {};
      collected.forEach((it, idx) => {
        sel[itemKey(it, idx)] = true;
      });
      setSelected(sel);
      if (errors.length > 0) {
        setIgError(errors.join(" | "));
      }
      if (collected.length > 0) {
        setIgMsg(`Found ${collected.length} public media item(s).`);
      }
    } finally {
      setInspecting(false);
    }
  };

  const handleBrowseDest = async () => {
    try {
      const picked = await api.pickFolder(destDir || undefined);
      if (picked) {
        const validated = await api.validateWritableDir(picked);
        setDestDir(validated);
        setIgError(null);
      }
    } catch (err: unknown) {
      setIgError(
        typeof err === "object" && err && "message" in err
          ? String((err as { message: unknown }).message)
          : String(err)
      );
    }
  };

  const selectedItems = items.filter((it, idx) => selected[itemKey(it, idx)]);

  const handleQueueSelected = async () => {
    if (selectedItems.length === 0) return;
    setIgError(null);
    setIgMsg(null);
    setQueuing(true);
    try {
      let targetDir = destDir.trim();
      if (targetDir) {
        targetDir = await api.validateWritableDir(targetDir);
      }
      let queued = 0;
      const errors: string[] = [];
      for (const it of selectedItems) {
        try {
          const ext = it.ext || (it.kind === "image" ? "jpg" : "mp4");
          const safeTitle = it.title
            .replace(/[\\/:*?"<>|]/g, "_")
            .trim()
            .slice(0, 60);
          await api.addDownload({
            url: it.url,
            fileName: safeTitle ? `${safeTitle}.${ext}` : undefined,
            outputDir: targetDir || undefined,
            categoryId: it.kind === "image" ? "cat-images" : "cat-videos",
            startImmediately: true,
          });
          queued += 1;
        } catch (err: unknown) {
          const msg =
            typeof err === "object" && err && "message" in err
              ? String((err as { message: unknown }).message)
              : String(err);
          errors.push(`${it.title}: ${msg}`);
        }
      }
      if (queued > 0) {
        setIgMsg(
          `Added ${queued} Instagram item(s) to the download queue. Check Downloads for live progress.`
        );
      }
      if (errors.length > 0) {
        setIgError(errors.join(" | "));
      }
    } finally {
      setQueuing(false);
    }
  };

  const toggleAll = (checked: boolean) => {
    const next: Record<string, boolean> = {};
    items.forEach((it, idx) => {
      next[itemKey(it, idx)] = checked;
    });
    setSelected(next);
  };

  return (
    <div className="av-card space-y-4 p-5 text-xs">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2.5">
          <div className="av-icon-box h-8 w-8 rounded-xl text-white">
            <Instagram className="h-4 w-4" />
          </div>
          <div>
            <h3 className="text-sm font-semibold text-white">
              Instagram Downloader
            </h3>
            <p className="text-[11px] text-zinc-400">
              Inspect public Reels, posts, images, and carousels. Paste one or more URLs (one per line for batch).
            </p>
          </div>
        </div>
      </div>

      <form onSubmit={handleInspect} className="space-y-3">
        <textarea
          rows={2}
          value={rawUrls}
          onChange={(e) => setRawUrls(e.target.value)}
          placeholder="https://www.instagram.com/reel/...&#10;https://www.instagram.com/p/..."
          className="av-input w-full px-3.5 py-2.5 font-mono text-[11px]"
        />
        <div className="flex flex-wrap items-center gap-2">
          <input
            type="text"
            value={destDir}
            onChange={(e) => setDestDir(e.target.value)}
            placeholder="Destination folder (default category folder)"
            className="av-input h-9 min-w-[200px] flex-1 px-3 text-[11px]"
          />
          <button
            type="button"
            onClick={() => void handleBrowseDest()}
            className="av-btn-secondary h-9 shrink-0 px-3 text-[11px]"
          >
            <FolderOpen className="h-3.5 w-3.5" />
            Browse…
          </button>
          <button
            type="submit"
            disabled={inspecting || !rawUrls.trim()}
            className="av-btn-primary h-9 shrink-0 px-4 text-[11px] disabled:opacity-60"
          >
            <Search className="h-3.5 w-3.5" />
            {inspecting ? "Inspecting…" : "Inspect Instagram"}
          </button>
        </div>
      </form>

      {igError && (
        <div className="rounded-xl border border-rose-500/30 bg-rose-500/10 px-3.5 py-2.5 text-rose-200">
          {igError}
        </div>
      )}
      {igMsg && (
        <div className="rounded-xl border border-emerald-400/30 bg-emerald-500/10 px-3.5 py-2.5 text-emerald-200">
          {igMsg}
        </div>
      )}

      {items.length > 0 && (
        <div className="space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-2 border-t border-white/[0.06] pt-3">
            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={() => toggleAll(true)}
                className="av-btn-secondary h-7 px-2.5 text-[10.5px]"
              >
                <CheckSquare className="h-3 w-3" />
                Select All
              </button>
              <button
                type="button"
                onClick={() => toggleAll(false)}
                className="av-btn-secondary h-7 px-2.5 text-[10.5px]"
              >
                <Square className="h-3 w-3" />
                Clear
              </button>
              <span className="text-[11px] text-zinc-400">
                {selectedItems.length} of {items.length} selected
              </span>
            </div>
            <button
              type="button"
              disabled={queuing || selectedItems.length === 0}
              onClick={() => void handleQueueSelected()}
              className="av-btn-primary h-8 px-4 text-[11px] disabled:opacity-50"
            >
              <Download className="h-3.5 w-3.5" />
              {queuing
                ? "Adding…"
                : `Queue Selected (${selectedItems.length})`}
            </button>
          </div>

          <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2 lg:grid-cols-3">
            {items.map((it, idx) => {
              const key = itemKey(it, idx);
              const checked = !!selected[key];
              return (
                <label
                  key={key}
                  className={`flex cursor-pointer gap-3 rounded-xl border p-2.5 transition ${
                    checked
                      ? "border-white/35 bg-white/[0.05]"
                      : "border-white/[0.07] bg-[#09090C] opacity-75 hover:opacity-100"
                  }`}
                >
                  <input
                    type="checkbox"
                    checked={checked}
                    onChange={(e) =>
                      setSelected((prev) => ({
                        ...prev,
                        [key]: e.target.checked,
                      }))
                    }
                    className="mt-1 h-4 w-4 shrink-0 accent-white"
                  />
                  {it.thumbnail ? (
                    <img
                      src={it.thumbnail}
                      alt={it.title}
                      className="h-14 w-14 shrink-0 rounded-lg border border-white/[0.08] object-cover"
                    />
                  ) : (
                    <div className="flex h-14 w-14 shrink-0 items-center justify-center rounded-lg border border-white/[0.08] bg-[#14141A] text-zinc-400">
                      {it.kind === "image" ? (
                        <ImageIcon className="h-5 w-5" />
                      ) : (
                        <Film className="h-5 w-5" />
                      )}
                    </div>
                  )}
                  <div className="min-w-0 flex-1">
                    <div className="truncate font-medium text-white">
                      {it.title}
                    </div>
                    <div className="mt-0.5 flex flex-wrap items-center gap-1.5 text-[10.5px] text-zinc-400">
                      <span className="rounded bg-white/[0.08] px-1.5 py-0.5 uppercase text-zinc-200">
                        {it.kind}
                      </span>
                      {it.width && it.height && (
                        <span>
                          {it.width}×{it.height}
                        </span>
                      )}
                      {it.durationSecs && (
                        <span>{formatDuration(Math.round(it.durationSecs))}</span>
                      )}
                    </div>
                  </div>
                </label>
              );
            })}
          </div>
        </div>
      )}
    </div>
  );
}
