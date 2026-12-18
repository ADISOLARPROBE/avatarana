import { useState } from "react";
import { Download, Film, Music, Search, ShieldAlert, X } from "lucide-react";
import type { MediaAsset } from "../types";

export function MediaGrabberView({
  onProbe,
  onDownload,
}: {
  onProbe: (url: string) => Promise<MediaAsset>;
  onDownload: (assetId: string, formatId?: string) => Promise<string>;
}) {
  const [url, setUrl] = useState("");
  const [probing, setProbing] = useState(false);
  const [downloadingFmt, setDownloadingFmt] = useState<string | null>(null);
  const [currentAsset, setCurrentAsset] = useState<MediaAsset | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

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
    setDownloadingFmt(formatId);
    try {
      await onDownload(assetId, formatId);
      setMessage(`Started download (${label}). Check Downloads for live progress.`);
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
              Paste a public video page, direct media link, HLS, or DASH stream URL to pick a quality and download immediately. No history is saved.
            </p>
          </div>
        </div>

        <form onSubmit={handleProbe} className="flex flex-wrap gap-2.5">
          <div className="relative min-w-[260px] flex-1">
            <Search className="pointer-events-none absolute left-3.5 top-1/2 h-4 w-4 -translate-y-1/2 text-zinc-500" />
            <input
              type="url"
              required
              placeholder="https://..."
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
