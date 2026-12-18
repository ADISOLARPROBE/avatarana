import type { ApplicationStatus, DownloadEventRecord } from "../types";
import { formatBytes, formatSpeed } from "../lib/format";

export function ActivityView({
  status,
  events,
}: {
  status: ApplicationStatus | null;
  events: DownloadEventRecord[];
}) {
  return (
    <div className="space-y-5">
      {status && (
        <div className="grid grid-cols-2 gap-3 sm:grid-cols-4">
          <StatCard label="Total Downloads" value={String(status.totalDownloads)} />
          <StatCard label="Active Transfers" value={String(status.activeDownloads)} />
          <StatCard label="Completed" value={String(status.completedDownloads)} />
          <StatCard
            label="Total Downloaded"
            value={`${formatBytes(status.totalDownloadedBytes)} · ${formatSpeed(status.totalSpeedBps)}`}
          />
        </div>
      )}

      <div className="rounded-2xl border border-white/[0.08] bg-[#111115] p-5">
        <h3 className="text-sm font-semibold text-white">
          Recent Engine Activity
        </h3>
        <div className="mt-4 divide-y divide-white/[0.05] text-xs">
          {events.length === 0 ? (
            <p className="py-6 text-center text-zinc-500">
              No lifecycle events recorded yet.
            </p>
          ) : (
            events.map((ev) => (
              <div
                key={ev.id}
                className="flex items-start justify-between gap-4 py-2.5"
              >
                <div className="min-w-0">
                  <span className="mr-2 inline-block rounded border border-white/15 bg-white/[0.06] px-1.5 py-0.5 font-mono text-[10px] text-white">
                    {ev.eventType}
                  </span>
                  <span className="break-words text-zinc-300">{ev.message}</span>
                </div>
                <span className="shrink-0 text-[11px] text-zinc-500">
                  {new Date(ev.createdAt).toLocaleTimeString()}
                </span>
              </div>
            ))
          )}
        </div>
      </div>
    </div>
  );
}

function StatCard({ label, value }: { label: string; value: string }) {
  return (
    <div className="rounded-2xl border border-white/[0.08] bg-[#111115] p-4">
      <div className="text-[11px] text-zinc-500">{label}</div>
      <div className="mt-1 text-base font-semibold text-white">{value}</div>
    </div>
  );
}
