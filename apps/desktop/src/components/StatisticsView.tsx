import { Activity, CheckCircle2, HardDrive, Zap } from "lucide-react";
import { formatBytes, formatSpeed } from "../lib/format";
import type { ApplicationStatus, Category, Download } from "../types";

export function StatisticsView({
  downloads,
  categories,
  status,
  speedHistory,
}: {
  downloads: Download[];
  categories: Category[];
  status: ApplicationStatus | null;
  speedHistory: number[];
}) {
  const completedCount = downloads.filter((d) => d.status === "completed").length;
  const failedCount = downloads.filter((d) => d.status === "failed").length;
  const peakBps = speedHistory.length > 0 ? Math.max(...speedHistory) : 0;

  const width = 640;
  const height = 160;
  const maxVal = Math.max(peakBps, 1024);
  const points =
    speedHistory.length >= 2
      ? speedHistory
          .map((bps, idx) => {
            const x = (idx / Math.max(1, speedHistory.length - 1)) * width;
            const y = height - 14 - (bps / maxVal) * (height - 28);
            return `${x.toFixed(1)},${y.toFixed(1)}`;
          })
          .join(" ")
      : `0,${height - 14} ${width},${height - 14}`;

  const categoryTotals = categories.map((cat) => {
    const items = downloads.filter((d) => d.categoryId === cat.id);
    const bytes = items.reduce((acc, d) => acc + (d.totalBytes ?? d.downloadedBytes), 0);
    return { cat, count: items.length, bytes };
  });
  const totalCatBytes = Math.max(
    1,
    categoryTotals.reduce((acc, c) => acc + c.bytes, 0)
  );

  const statCards = [
    {
      label: "Total Downloaded",
      value: formatBytes(status?.totalDownloadedBytes ?? 0),
      sub: `${downloads.length} tracked files`,
      icon: <HardDrive className="h-4 w-4" />,
    },
    {
      label: "Peak Session Speed",
      value: formatSpeed(peakBps),
      sub: `Live: ${formatSpeed(status?.totalSpeedBps ?? 0)}`,
      icon: <Zap className="h-4 w-4" />,
    },
    {
      label: "Disk Write Throughput",
      value: formatSpeed(status?.diskWriteBps ?? 0),
      sub: `${status?.activeConnections ?? 0} active sockets`,
      icon: <Activity className="h-4 w-4" />,
    },
    {
      label: "Completed Jobs",
      value: String(completedCount),
      sub: `${failedCount} failed`,
      icon: <CheckCircle2 className="h-4 w-4" />,
    },
  ];

  return (
    <div className="space-y-5 text-xs">
      {/* Uniform KPI Row with centered icon boxes */}
      <div className="grid grid-cols-1 gap-3.5 sm:grid-cols-2 lg:grid-cols-4">
        {statCards.map((card) => (
          <div
            key={card.label}
            className="av-card flex flex-col justify-between p-4"
          >
            <div className="flex items-center justify-between gap-2">
              <span className="text-[11px] font-medium text-zinc-400">
                {card.label}
              </span>
              <span className="av-icon-box h-8 w-8 rounded-xl text-zinc-200">
                {card.icon}
              </span>
            </div>
            <div className="mt-3 font-mono text-2xl font-semibold tracking-tight text-white tabular-nums">
              {card.value}
            </div>
            <div className="mt-1 text-[11px] text-zinc-500">{card.sub}</div>
          </div>
        ))}
      </div>

      {/* Live Throughput Chart */}
      <div className="av-card p-5">
        <div className="mb-3.5 flex flex-wrap items-center justify-between gap-2">
          <div>
            <h3 className="text-sm font-semibold text-white">Live Throughput History</h3>
            <p className="mt-0.5 text-[11px] text-zinc-500">
              Rolling 60-second aggregate transfer speed
            </p>
          </div>
          <span className="rounded-full border border-white/[0.10] bg-[#17171C] px-3 py-1 font-mono text-[11px] text-zinc-200 tabular-nums">
            {formatSpeed(status?.totalSpeedBps ?? 0)} · Peak {formatSpeed(peakBps)}
          </span>
        </div>
        <svg
          viewBox={`0 0 ${width} ${height}`}
          className="h-40 w-full rounded-2xl border border-white/[0.06] bg-[#08080A]"
        >
          <polyline
            fill="none"
            stroke="#ffffff"
            strokeWidth="2.2"
            strokeLinejoin="round"
            strokeLinecap="round"
            points={points}
          />
        </svg>
      </div>

      {/* Volume by Category */}
      <div className="av-card p-5">
        <h3 className="mb-3.5 text-sm font-semibold text-white">Volume by Category</h3>
        <div className="space-y-3">
          {categoryTotals.map(({ cat, count, bytes }) => {
            const pct = Math.min(100, Math.round((bytes / totalCatBytes) * 100));
            return (
              <div key={cat.id} className="space-y-1.5">
                <div className="flex justify-between text-[11.5px]">
                  <span className="font-medium text-zinc-200">
                    {cat.name}{" "}
                    <span className="font-normal text-zinc-500">({count})</span>
                  </span>
                  <span className="font-mono text-zinc-400 tabular-nums">
                    {formatBytes(bytes)}
                  </span>
                </div>
                <div className="h-2 w-full overflow-hidden rounded-full bg-white/[0.06]">
                  <div
                    className="h-full rounded-full bg-white transition-all"
                    style={{ width: `${count > 0 ? Math.max(pct, 3) : 0}%` }}
                  />
                </div>
              </div>
            );
          })}
        </div>
      </div>
    </div>
  );
}
