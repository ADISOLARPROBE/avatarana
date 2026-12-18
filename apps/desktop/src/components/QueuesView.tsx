import { useState } from "react";
import { Clock, Pause, Play, Plus, Trash2 } from "lucide-react";
import type { CreateQueueRequest, Queue } from "../types";

export function QueuesView({
  queues,
  onCreate,
  onStart,
  onStop,
  onDelete,
}: {
  queues: Queue[];
  onCreate: (req: CreateQueueRequest) => Promise<void>;
  onStart: (id: string) => Promise<void>;
  onStop: (id: string) => Promise<void>;
  onDelete: (id: string) => Promise<void>;
}) {
  const [name, setName] = useState("");
  const [maxConcurrent, setMaxConcurrent] = useState(2);
  const [scheduleStart, setScheduleStart] = useState("");
  const [scheduleStop, setScheduleStop] = useState("");
  const [busy, setBusy] = useState(false);

  const handleCreate = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!name.trim()) return;
    setBusy(true);
    try {
      await onCreate({
        name: name.trim(),
        maxConcurrent,
        scheduleStart: scheduleStart.trim() || undefined,
        scheduleStop: scheduleStop.trim() || undefined,
        orderingPolicy: "fifo",
      });
      setName("");
      setScheduleStart("");
      setScheduleStop("");
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="space-y-5 text-xs">
      <form
        onSubmit={handleCreate}
        className="av-card space-y-4 p-5 shadow-[0_12px_32px_rgba(0,0,0,0.3)]"
      >
        <div className="flex items-center gap-3.5">
          <div className="av-icon-box h-10 w-10">
            <Clock className="h-5 w-5" />
          </div>
          <div>
            <h2 className="text-sm font-semibold text-white">Download Queues &amp; Scheduler</h2>
            <p className="mt-0.5 text-zinc-400">
              Group downloads into scheduled windows and control concurrency per queue.
            </p>
          </div>
        </div>
        <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-5">
          <input
            type="text"
            required
            placeholder="New queue name (e.g. Overnight)"
            value={name}
            onChange={(e) => setName(e.target.value)}
            className="av-input h-10 px-3.5 sm:col-span-2"
          />
          <input
            type="text"
            placeholder="Start HH:MM (optional)"
            value={scheduleStart}
            onChange={(e) => setScheduleStart(e.target.value)}
            className="av-input h-10 px-3.5"
          />
          <input
            type="text"
            placeholder="Stop HH:MM (optional)"
            value={scheduleStop}
            onChange={(e) => setScheduleStop(e.target.value)}
            className="av-input h-10 px-3.5"
          />
          <div className="flex gap-2">
            <input
              type="number"
              min={1}
              max={16}
              value={maxConcurrent}
              onChange={(e) => setMaxConcurrent(Number(e.target.value) || 1)}
              title="Max concurrent downloads"
              className="av-input h-10 w-16 px-2 text-center"
            />
            <button
              type="submit"
              disabled={busy}
              className="av-btn-primary h-10 flex-1 px-4 text-xs"
            >
              <Plus className="h-4 w-4" /> Create
            </button>
          </div>
        </div>
      </form>

      <div className="grid grid-cols-1 gap-3.5 md:grid-cols-2">
        {queues.map((q) => (
          <div
            key={q.id}
            className="av-card flex items-center justify-between gap-3 p-4"
          >
            <div className="flex min-w-0 items-center gap-3.5">
              <div className="av-icon-box h-10 w-10">
                <Clock className="h-4 w-4" />
              </div>
              <div className="min-w-0 space-y-1">
                <div className="flex items-center gap-2">
                  <span className="truncate text-sm font-semibold text-white">{q.name}</span>
                  <span
                    className={`rounded-full px-2 py-0.5 text-[10px] font-medium ${
                      q.enabled
                        ? "bg-white text-[#09090B]"
                        : "bg-white/[0.06] text-zinc-400"
                    }`}
                  >
                    {q.enabled ? "Active" : "Stopped"}
                  </span>
                </div>
                <div className="flex items-center gap-3 text-[11px] text-zinc-400">
                  <span>Max concurrent: {q.maxConcurrent}</span>
                  {(q.scheduleStart || q.scheduleStop) && (
                    <span className="inline-flex items-center gap-1 text-zinc-200">
                      <Clock className="h-3 w-3" />
                      {q.scheduleStart ?? "--:--"} → {q.scheduleStop ?? "--:--"}
                    </span>
                  )}
                </div>
              </div>
            </div>

            <div className="flex shrink-0 items-center gap-1.5">
              {q.enabled ? (
                <button
                  type="button"
                  onClick={() => void onStop(q.id)}
                  className="av-btn-secondary h-8 px-3 text-[11px]"
                >
                  <Pause className="h-3 w-3" /> Stop
                </button>
              ) : (
                <button
                  type="button"
                  onClick={() => void onStart(q.id)}
                  className="av-btn-primary h-8 px-3 text-[11px]"
                >
                  <Play className="h-3 w-3" /> Start
                </button>
              )}
              {q.id !== "queue-main" && (
                <button
                  type="button"
                  onClick={() => void onDelete(q.id)}
                  className="flex h-8 w-8 items-center justify-center rounded-lg text-zinc-500 transition hover:bg-white/[0.07] hover:text-rose-400"
                >
                  <Trash2 className="h-3.5 w-3.5" />
                </button>
              )}
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}
