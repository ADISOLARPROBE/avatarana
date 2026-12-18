import { useState } from "react";
import { Magnet, Pause, Play, Trash2 } from "lucide-react";
import type { TorrentJob } from "../types";
import { formatBytes, formatSpeed } from "../lib/format";

export function TorrentsView({
  torrents,
  onAdd,
  onPause,
  onResume,
  onRemove,
}: {
  torrents: TorrentJob[];
  onAdd: (source: string, sequential: boolean) => Promise<void>;
  onPause: (id: string) => Promise<void>;
  onResume: (id: string) => Promise<void>;
  onRemove: (id: string) => Promise<void>;
}) {
  const [source, setSource] = useState("");
  const [sequential, setSequential] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [adding, setAdding] = useState(false);

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    setAdding(true);
    try {
      await onAdd(source.trim(), sequential);
      setSource("");
    } catch (err: unknown) {
      setError(
        typeof err === "object" && err && "message" in err
          ? String((err as { message: unknown }).message)
          : String(err)
      );
    } finally {
      setAdding(false);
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
            <Magnet className="h-5 w-5" />
          </div>
          <div>
            <h2 className="text-sm font-semibold text-white">BitTorrent Transfers</h2>
            <p className="mt-0.5 text-zinc-400">
              Add a magnet link or local `.torrent` file path to begin downloading.
            </p>
          </div>
        </div>

        {error && (
          <div className="rounded-xl border border-rose-500/30 bg-rose-500/10 px-3.5 py-2.5 text-rose-200">
            {error}
          </div>
        )}
        <div className="flex flex-wrap gap-2.5">
          <input
            type="text"
            required
            placeholder="magnet:?xt=urn:btih:… or path to .torrent file"
            value={source}
            onChange={(e) => setSource(e.target.value)}
            className="av-input h-10 min-w-[260px] flex-1 px-3.5"
          />
          <button
            type="submit"
            disabled={adding}
            className="av-btn-primary h-10 px-5 text-xs shadow-[0_2px_16px_rgba(255,255,255,0.12)]"
          >
            <Magnet className="h-4 w-4" />
            {adding ? "Adding…" : "Start Torrent"}
          </button>
        </div>
        <label className="inline-flex cursor-pointer items-center gap-2 text-zinc-400">
          <input
            type="checkbox"
            checked={sequential}
            onChange={(e) => setSequential(e.target.checked)}
            className="accent-white"
          />
          Download pieces in sequential order (ideal for media preview)
        </label>
      </form>

      <div className="space-y-3">
        {torrents.length === 0 ? (
          <div className="av-card flex flex-col items-center justify-center py-20 text-center">
            <div className="av-icon-box mb-3.5 h-12 w-12 rounded-2xl text-zinc-200">
              <Magnet className="h-5 w-5" />
            </div>
            <p className="text-sm font-semibold text-white">No active torrents</p>
            <p className="mt-1 text-xs text-zinc-500">
              Paste a magnet link or `.torrent` path above to start a transfer.
            </p>
          </div>
        ) : (
          torrents.map((t) => {
            const pct =
              t.pieceCount > 0 ? (t.piecesCompleted / t.pieceCount) * 100 : 0;
            return (
              <div
                key={t.id}
                className="av-card space-y-2.5 p-4"
              >
                <div className="flex items-start justify-between gap-4">
                  <div className="min-w-0">
                    <div className="flex items-center gap-2">
                      <span className="truncate text-sm font-semibold text-white">
                        {t.name}
                      </span>
                      <span className="rounded-full border border-white/10 bg-white/[0.06] px-2.5 py-0.5 text-[10px] capitalize text-zinc-200">
                        {t.status}
                      </span>
                    </div>
                    <div className="mt-0.5 text-[11px] text-zinc-500">
                      {t.peersConnected} {t.peersConnected === 1 ? "peer" : "peers"} connected
                    </div>
                  </div>
                  <div className="flex items-center gap-1">
                    {t.status === "downloading" || t.status === "queued" ? (
                      <button
                        type="button"
                        onClick={() => void onPause(t.id)}
                        className="flex h-8 w-8 items-center justify-center rounded-lg text-zinc-400 transition hover:bg-white/[0.08] hover:text-white"
                      >
                        <Pause className="h-3.5 w-3.5" />
                      </button>
                    ) : t.status !== "completed" ? (
                      <button
                        type="button"
                        onClick={() => void onResume(t.id)}
                        className="flex h-8 w-8 items-center justify-center rounded-lg text-white transition hover:bg-white/[0.10]"
                      >
                        <Play className="h-3.5 w-3.5" />
                      </button>
                    ) : null}
                    <button
                      type="button"
                      onClick={() => void onRemove(t.id)}
                      className="flex h-8 w-8 items-center justify-center rounded-lg text-zinc-500 transition hover:bg-white/[0.08] hover:text-rose-400"
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                    </button>
                  </div>
                </div>

                <div className="flex justify-between text-[11px] text-zinc-400">
                  <span>
                    {formatBytes(t.downloadedBytes)} / {formatBytes(t.totalBytes)} ({pct.toFixed(1)}%)
                  </span>
                  <span className="font-mono">{formatSpeed(t.downloadSpeedBps)}</span>
                </div>
                <div className="h-1.5 overflow-hidden rounded-full bg-white/[0.07]">
                  <div
                    className="h-full rounded-full bg-gradient-to-r from-zinc-300 via-white to-white"
                    style={{ width: `${pct}%` }}
                  />
                </div>
                {t.errorMessage && (
                  <div className="text-[11px] text-amber-300">{t.errorMessage}</div>
                )}
              </div>
            );
          })
        )}
      </div>
    </div>
  );
}
