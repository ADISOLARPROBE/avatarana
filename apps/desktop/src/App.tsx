import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  AlertTriangle,
  ArrowLeft,
  ArrowRight,
  BarChart3,
  CheckCircle2,
  ChevronDown,
  ChevronRight,
  ClipboardCheck,
  Clock,
  FileUp,
  Film,
  Folder,
  FolderPlus,
  Globe,
  Layers,
  ListOrdered,
  Magnet,
  Maximize2,
  Minimize2,
  PanelLeftClose,
  PanelLeftOpen,
  Pause,
  PauseCircle,
  Play,
  Plus,
  Search,
  Settings as SettingsIcon,
  Volume2,
  VolumeX,
  Wrench,
} from "lucide-react";
import { api } from "./lib/tauri";
import { formatBytes, formatSpeed } from "./lib/format";
import { playCompletionSound, playFailureSound } from "./lib/sounds";
import logoImg from "./assets/logo.png";
import type {
  ApiTokenRecord,
  AppSettings,
  ApplicationStatus,
  Category,
  CrawlDetail,
  CrawlJob,
  Download,
  DownloadDetail,
  DownloadStatus,
  IncomingDownloadPrompt,
  PluginRecord,
  Queue,
  TorrentJob,
} from "./types";
import { CategoryFolderCards } from "./components/CategoryFolderCards";
import {
  DownloadsTable,
  type SortDir,
  type SortKey,
} from "./components/DownloadsTable";
import { InspectorDrawer } from "./components/InspectorDrawer";
import {
  AddDownloadModal,
  ImportUrlsModal,
  NewCategoryModal,
  RemoveConfirmModal,
} from "./components/Modals";
import { SettingsView } from "./components/SettingsView";
import { QueuesView } from "./components/QueuesView";
import { MediaGrabberView } from "./components/MediaGrabberView";
import { CrawlerView } from "./components/CrawlerView";
import { TorrentsView } from "./components/TorrentsView";
import { ToolsView } from "./components/ToolsView";
import { StatisticsView } from "./components/StatisticsView";

type PrimarySection =
  | "downloads"
  | "media"
  | "crawler"
  | "torrents"
  | "queues"
  | "tools"
  | "stats"
  | "settings";

type StatusFilterView =
  | "all"
  | "active"
  | "queued"
  | "paused"
  | "completed"
  | "failed";

interface NavSnapshot {
  section: PrimarySection;
  view: StatusFilterView;
  categoryId: string | null;
}

export function App() {
  const [downloads, setDownloads] = useState<Download[]>([]);
  const [categories, setCategories] = useState<Category[]>([]);
  const [queues, setQueues] = useState<Queue[]>([]);
  const [crawlJobs, setCrawlJobs] = useState<CrawlJob[]>([]);
  const [activeCrawlDetail, setActiveCrawlDetail] = useState<CrawlDetail | null>(null);
  const [torrents, setTorrents] = useState<TorrentJob[]>([]);
  const [apiTokens, setApiTokens] = useState<ApiTokenRecord[]>([]);
  const [plugins, setPlugins] = useState<PluginRecord[]>([]);
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [appStatus, setAppStatus] = useState<ApplicationStatus | null>(null);

  const [section, setSection] = useState<PrimarySection>("downloads");
  const [statusView, setStatusView] = useState<StatusFilterView>("all");
  const [selectedCategoryId, setSelectedCategoryId] = useState<string | null>(null);
  const [sidebarOpen, setSidebarOpen] = useState(true);
  const [categoriesExpanded, setCategoriesExpanded] = useState(true);
  const [search, setSearch] = useState("");
  const [sortKey, setSortKey] = useState<SortKey>("fileName");
  const [sortDir, setSortDir] = useState<SortDir>("asc");

  const [navHistory, setNavHistory] = useState<NavSnapshot[]>([
    { section: "downloads", view: "all", categoryId: null },
  ]);
  const [navIndex, setNavIndex] = useState(0);

  const [inspectorDetail, setInspectorDetail] = useState<DownloadDetail | null>(null);
  const [showAddModal, setShowAddModal] = useState(false);
  const [incomingPrompt, setIncomingPrompt] =
    useState<IncomingDownloadPrompt | null>(null);
  const [showImportModal, setShowImportModal] = useState(false);
  const [showCategoryModal, setShowCategoryModal] = useState(false);
  const [removeTarget, setRemoveTarget] = useState<Download | null>(null);
  const [toastMsg, setToastMsg] = useState<string | null>(null);
  const [miniMode, setMiniMode] = useState(false);
  const [soundEnabled, setSoundEnabled] = useState<boolean>(
    () => localStorage.getItem("avatarana.sound") !== "false"
  );
  const [clipboardMonitor, setClipboardMonitor] = useState<boolean>(
    () => localStorage.getItem("avatarana.clipboard") === "true"
  );
  const [clipboardCandidate, setClipboardCandidate] = useState<string | null>(null);
  const [speedHistory, setSpeedHistory] = useState<number[]>([0, 0]);
  const lastSeenClipboardRef = useRef<string>("");

  const isMac =
    typeof navigator !== "undefined" &&
    /mac/i.test(navigator.platform || navigator.userAgent);

  const searchInputRef = useRef<HTMLInputElement>(null);
  const soundEnabledRef = useRef(soundEnabled);
  soundEnabledRef.current = soundEnabled;

  const showToast = (msg: string) => {
    setToastMsg(msg);
    setTimeout(() => setToastMsg(null), 2500);
  };

  const refreshAll = useCallback(async () => {
    const [dls, cats, st, cfg, qs, crawls, tors, toks, plugs] =
      await Promise.all([
        api.listDownloads(),
        api.listCategories(),
        api.getApplicationStatus(),
        api.getSettings(),
        api.listQueues(),
        api.listCrawlJobs(),
        api.listTorrents(),
        api.listApiTokens(),
        api.listPlugins(),
      ]);
    setDownloads(dls);
    setCategories(cats);
    setAppStatus(st);
    setSettings(cfg);
    setQueues(qs);
    setCrawlJobs(crawls);
    setTorrents(tors);
    setApiTokens(toks);
    setPlugins(plugs);
  }, []);

  useEffect(() => {
    void refreshAll();
    void api
      .takePendingPrompts()
      .then((pending) => {
        if (pending.length > 0) {
          setIncomingPrompt(pending[pending.length - 1]);
        }
      })
      .catch(() => {});
  }, [refreshAll]);

  useEffect(() => {
    let unlistenPrompt: (() => void) | undefined;
    let unlistenUpdate: (() => void) | undefined;

    void api
      .subscribeDownloadPrompts((prompt) => {
        setIncomingPrompt(prompt);
      })
      .then((fn) => {
        unlistenPrompt = fn;
      });

    void api
      .subscribeDownloadPromptUpdates((updated) => {
        setIncomingPrompt((prev) => {
          if (
            prev &&
            prev.browserDownloadId !== null &&
            prev.browserDownloadId === updated.browserDownloadId
          ) {
            return {
              ...prev,
              url: updated.url || prev.url,
              fileName: updated.fileName ?? prev.fileName,
              fileSize: updated.fileSize ?? prev.fileSize,
              mime: updated.mime ?? prev.mime,
            };
          }
          return prev;
        });
      })
      .then((fn) => {
        unlistenUpdate = fn;
      });

    return () => {
      if (unlistenPrompt) unlistenPrompt();
      if (unlistenUpdate) unlistenUpdate();
    };
  }, []);

  // Global keyboard shortcuts: Ctrl+F / Ctrl+K -> Search, Ctrl+N -> New Download
  useEffect(() => {
    const handler = (e: KeyboardEvent) => {
      if (e.ctrlKey || e.metaKey) {
        const key = e.key.toLowerCase();
        if (key === "f" || key === "k") {
          e.preventDefault();
          searchInputRef.current?.focus();
        } else if (key === "n") {
          e.preventDefault();
          setShowAddModal(true);
        }
      }
    };
    window.addEventListener("keydown", handler);
    return () => window.removeEventListener("keydown", handler);
  }, []);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    void api
      .subscribeEvents((ev) => {
        if (ev.type === "progress") {
          setDownloads((prev) =>
            prev.map((d) =>
              d.id === ev.download_id
                ? {
                    ...d,
                    downloadedBytes: ev.downloaded_bytes,
                    totalBytes: ev.total_bytes,
                    speedBps: ev.speed_bps,
                    etaSeconds: ev.eta_seconds,
                    activeSegments: ev.active_segments,
                    status: "downloading",
                  }
                : d
            )
          );
        } else if (ev.type === "torrent_progress") {
          setTorrents((prev) =>
            prev.map((t) =>
              t.id === ev.torrent_id
                ? {
                    ...t,
                    downloadedBytes: ev.downloaded_bytes,
                    totalBytes: ev.total_bytes,
                    downloadSpeedBps: ev.download_speed_bps,
                    piecesCompleted: ev.pieces_completed,
                    pieceCount: ev.piece_count,
                    peersConnected: ev.peers_connected,
                    status: ev.status,
                  }
                : t
            )
          );
        } else {
          if (ev.type === "completed") {
            playCompletionSound(soundEnabledRef.current);
          } else if (ev.type === "failed") {
            playFailureSound(soundEnabledRef.current);
          }
          void refreshAll();
          if (
            inspectorDetail &&
            "download_id" in ev &&
            ev.download_id === inspectorDetail.download.id
          ) {
            void api
              .getDownload(inspectorDetail.download.id)
              .then(setInspectorDetail);
          }
        }
      })
      .then((fn) => {
        unlisten = fn;
      });

    return () => {
      if (unlisten) unlisten();
    };
  }, [refreshAll, inspectorDetail]);

  const navigate = (next: NavSnapshot) => {
    const sliced = navHistory.slice(0, navIndex + 1);
    setNavHistory([...sliced, next]);
    setNavIndex(sliced.length);
    setSection(next.section);
    setStatusView(next.view);
    setSelectedCategoryId(next.categoryId);
  };

  const canBack = navIndex > 0;
  const canForward = navIndex < navHistory.length - 1;

  const goBack = () => {
    if (!canBack) return;
    const snap = navHistory[navIndex - 1];
    setNavIndex(navIndex - 1);
    setSection(snap.section);
    setStatusView(snap.view);
    setSelectedCategoryId(snap.categoryId);
  };

  const goForward = () => {
    if (!canForward) return;
    const snap = navHistory[navIndex + 1];
    setNavIndex(navIndex + 1);
    setSection(snap.section);
    setStatusView(snap.view);
    setSelectedCategoryId(snap.categoryId);
  };

  const totalLiveSpeed = useMemo(
    () => downloads.reduce((acc, d) => acc + (d.speedBps || 0), 0),
    [downloads]
  );

  useEffect(() => {
    const timer = setInterval(() => {
      setSpeedHistory((prev) => [...prev.slice(-59), totalLiveSpeed]);
    }, 1000);
    return () => clearInterval(timer);
  }, [totalLiveSpeed]);

  useEffect(() => {
    if (!clipboardMonitor) return;
    const inspectClipboard = async () => {
      try {
        const text = (await navigator.clipboard.readText()).trim();
        if (!text || text === lastSeenClipboardRef.current) return;
        if (!/^(https?:\/\/|magnet:\?xt=urn:btih:)/i.test(text)) return;
        lastSeenClipboardRef.current = text;
        setClipboardCandidate(text);
      } catch {
        // Ignore clipboard unavailability quietly.
      }
    };
    const onFocus = () => void inspectClipboard();
    window.addEventListener("focus", onFocus);
    void inspectClipboard();
    return () => window.removeEventListener("focus", onFocus);
  }, [clipboardMonitor]);

  const counts = useMemo(() => {
    const activeStatuses: DownloadStatus[] = [
      "downloading",
      "preparing",
      "verifying",
      "retrying",
    ];
    return {
      all: downloads.length,
      active: downloads.filter((d) => activeStatuses.includes(d.status)).length,
      queued: downloads.filter((d) => d.status === "queued").length,
      paused: downloads.filter((d) => d.status === "paused").length,
      completed: downloads.filter((d) => d.status === "completed").length,
      failed: downloads.filter((d) => d.status === "failed").length,
    };
  }, [downloads]);

  const filteredDownloads = useMemo(() => {
    let list = [...downloads];
    if (statusView === "active") {
      list = list.filter((d) =>
        ["downloading", "preparing", "verifying", "retrying"].includes(d.status)
      );
    } else if (statusView !== "all") {
      list = list.filter((d) => d.status === statusView);
    }

    if (selectedCategoryId) {
      list = list.filter((d) => d.categoryId === selectedCategoryId);
    }

    const q = search.trim().toLowerCase();
    if (q) {
      list = list.filter(
        (d) =>
          (d.fileName ?? "").toLowerCase().includes(q) ||
          d.sourceUrl.toLowerCase().includes(q)
      );
    }

    list.sort((a, b) => {
      let cmp = 0;
      if (sortKey === "fileName") {
        cmp = (a.fileName ?? a.sourceUrl).localeCompare(b.fileName ?? b.sourceUrl);
      } else if (sortKey === "status") {
        cmp = a.status.localeCompare(b.status);
      } else if (sortKey === "size") {
        cmp = (a.totalBytes ?? a.downloadedBytes) - (b.totalBytes ?? b.downloadedBytes);
      } else {
        cmp = a.sourceUrl.localeCompare(b.sourceUrl);
      }
      return sortDir === "asc" ? cmp : -cmp;
    });

    return list;
  }, [downloads, statusView, selectedCategoryId, search, sortKey, sortDir]);

  const handleSort = (key: SortKey) => {
    if (sortKey === key) {
      setSortDir((prev) => (prev === "asc" ? "desc" : "asc"));
    } else {
      setSortKey(key);
      setSortDir("asc");
    }
  };

  const openInspector = async (dl: Download) => {
    const detail = await api.getDownload(dl.id);
    setInspectorDetail(detail);
  };

  const handleExport = async () => {
    const json = await api.exportDownloadsJson();
    await navigator.clipboard.writeText(json);
    showToast("Copied download list backup to clipboard.");
  };

  const breadcrumbLabel = useMemo(() => {
    if (section === "queues") return "Queues & Scheduler";
    if (section === "media") return "Media Grabber";
    if (section === "crawler") return "Website Crawler";
    if (section === "torrents") return "BitTorrent";
    if (section === "tools") return "Batch & Archive Tools";
    if (section === "stats") return "Statistics";
    if (section === "settings") return "Settings";
    if (selectedCategoryId) {
      const cat = categories.find((c) => c.id === selectedCategoryId);
      return cat ? cat.name : "Folder";
    }
    const labels: Record<StatusFilterView, string> = {
      all: "All Downloads",
      active: "Active Transfers",
      queued: "Queued",
      paused: "Paused",
      completed: "Completed",
      failed: "Failed",
    };
    return labels[statusView];
  }, [section, selectedCategoryId, categories, statusView]);

  if (miniMode) {
    const activeItems = downloads.filter((d) =>
      ["downloading", "preparing", "verifying", "retrying"].includes(d.status)
    );
    return (
      <div className="absolute inset-0 flex flex-col justify-between overflow-hidden bg-[#08080A] p-4 text-xs text-zinc-100">
        <div className="flex shrink-0 items-center justify-between border-b border-white/[0.08] pb-3">
          <div className="flex items-center gap-2">
            <img src={logoImg} alt="Avatarana" className="h-5 w-5 rounded-full" />
            <span className="font-mono text-xs font-bold tracking-[0.18em] text-white">
              AVATARANA
            </span>
          </div>
          <div className="flex items-center gap-2">
            <span className="font-mono text-[11px] text-zinc-300">
              {formatSpeed(totalLiveSpeed)}
            </span>
            <button
              type="button"
              onClick={() => setShowAddModal(true)}
              className="rounded-full bg-white px-3 py-1 text-[11px] font-semibold text-[#09090B]"
            >
              + Add
            </button>
            <button
              type="button"
              title="Restore full window"
              onClick={() => setMiniMode(false)}
              className="rounded-lg border border-white/15 p-1.5 text-zinc-300 hover:text-white"
            >
              <Maximize2 className="h-3.5 w-3.5" />
            </button>
          </div>
        </div>
        <div className="my-3 min-h-0 flex-1 space-y-2 overflow-y-auto overscroll-contain">
          {activeItems.length === 0 ? (
            <div className="py-8 text-center text-zinc-500">
              No active transfers ({downloads.length} total)
            </div>
          ) : (
            activeItems.map((d) => {
              const pct =
                d.totalBytes && d.totalBytes > 0
                  ? Math.min(100, Math.round((d.downloadedBytes / d.totalBytes) * 100))
                  : 0;
              return (
                <div
                  key={d.id}
                  className="rounded-xl border border-white/[0.08] bg-[#111115] p-3"
                >
                  <div className="flex justify-between">
                    <span className="truncate font-medium text-white">
                      {d.fileName ?? d.sourceUrl}
                    </span>
                    <span className="font-mono text-zinc-400">
                      {pct}% · {formatSpeed(d.speedBps)}
                    </span>
                  </div>
                  <div className="mt-2 h-1.5 overflow-hidden rounded-full bg-white/[0.08]">
                    <div className="h-full bg-white" style={{ width: `${pct}%` }} />
                  </div>
                  <div className="mt-1 text-[10px] text-zinc-500">
                    {formatBytes(d.downloadedBytes)} / {d.totalBytes ? formatBytes(d.totalBytes) : "—"}
                  </div>
                </div>
              );
            })
          )}
        </div>
        <div className="flex shrink-0 items-center justify-between border-t border-white/[0.08] pt-3">
          <div className="flex gap-2">
            <button
              type="button"
              onClick={() => void api.pauseAll().then(refreshAll)}
              className="rounded-full border border-white/15 px-3 py-1 text-zinc-200 hover:border-white/40"
            >
              Pause All
            </button>
            <button
              type="button"
              onClick={() => void api.resumeAll().then(refreshAll)}
              className="rounded-full border border-white/15 px-3 py-1 text-zinc-200 hover:border-white/40"
            >
              Resume All
            </button>
          </div>
          <span className="text-[11px] text-zinc-500">{counts.completed} completed</span>
        </div>
        {showAddModal && (
          <AddDownloadModal
            categories={categories}
            defaultSegments={settings?.defaultSegments ?? 8}
            defaultConflictPolicy={settings?.conflictPolicy ?? "rename"}
            onClose={() => setShowAddModal(false)}
            onSubmit={async (req) => {
              await api.addDownload(req);
              await refreshAll();
            }}
          />
        )}
      </div>
    );
  }

  return (
    <div className="absolute inset-0 flex overflow-hidden bg-[#050506] p-2.5 pl-0 text-zinc-100">
      {/* Far-left pinned icon rail — all icons strictly centered with crisp micro-labels */}
      <nav className="flex h-full w-[82px] shrink-0 flex-col items-center justify-between bg-[#050506] py-3">
        <div className="flex w-full flex-col items-center gap-1.5">
          <button
            type="button"
            title="Avatarana"
            onClick={() =>
              navigate({ section: "downloads", view: "all", categoryId: null })
            }
            className="mb-3 flex h-10 w-10 items-center justify-center rounded-2xl border border-white/15 bg-white/[0.04] p-1 shadow-[0_0_20px_rgba(255,255,255,0.08)] transition hover:border-white/40"
          >
            <img
              src={logoImg}
              alt="Avatarana"
              className="h-full w-full rounded-xl object-cover"
            />
          </button>

          <RailButton
            active={section === "downloads"}
            label="Files"
            title="Downloads"
            onClick={() =>
              navigate({ section: "downloads", view: "all", categoryId: null })
            }
          >
            <Layers className="h-[18px] w-[18px]" />
          </RailButton>
          <RailButton
            active={section === "media"}
            label="Media"
            title="Media Grabber"
            onClick={() =>
              navigate({ section: "media", view: statusView, categoryId: null })
            }
          >
            <Film className="h-[18px] w-[18px]" />
          </RailButton>
          <RailButton
            active={section === "crawler"}
            label="Crawler"
            title="Website Crawler"
            onClick={() =>
              navigate({ section: "crawler", view: statusView, categoryId: null })
            }
          >
            <Globe className="h-[18px] w-[18px]" />
          </RailButton>
          <RailButton
            active={section === "torrents"}
            label="Torrents"
            title="BitTorrent"
            onClick={() =>
              navigate({ section: "torrents", view: statusView, categoryId: null })
            }
          >
            <Magnet className="h-[18px] w-[18px]" />
          </RailButton>
          <RailButton
            active={section === "queues"}
            label="Queues"
            title="Queues & Scheduler"
            onClick={() =>
              navigate({ section: "queues", view: statusView, categoryId: null })
            }
          >
            <ListOrdered className="h-[18px] w-[18px]" />
          </RailButton>
          <RailButton
            active={section === "tools"}
            label="Tools"
            title="Batch & Archive Tools"
            onClick={() =>
              navigate({ section: "tools", view: statusView, categoryId: null })
            }
          >
            <Wrench className="h-[18px] w-[18px]" />
          </RailButton>
          <RailButton
            active={section === "stats"}
            label="Stats"
            title="Statistics"
            onClick={() =>
              navigate({ section: "stats", view: statusView, categoryId: null })
            }
          >
            <BarChart3 className="h-[18px] w-[18px]" />
          </RailButton>
        </div>

        <div className="flex w-full flex-col items-center">
          <button
            type="button"
            title="Settings"
            aria-label="Settings"
            onClick={() =>
              navigate({ section: "settings", view: statusView, categoryId: null })
            }
            className={`flex h-11 w-11 items-center justify-center rounded-full border transition ${
              section === "settings"
                ? "border-white bg-white text-[#09090B] shadow-[0_0_20px_rgba(255,255,255,0.22)]"
                : "border-white/[0.10] bg-[#16161A] text-zinc-300 hover:border-white/30 hover:text-white"
            }`}
          >
            <SettingsIcon className="h-[18px] w-[18px]" />
          </button>
        </div>
      </nav>

      {/* Rounded Inset Workspace Shell (inspired by reference) */}
      <div className="av-canvas flex h-full min-h-0 min-w-0 flex-1 overflow-hidden rounded-[24px]">
        {/* Secondary Pinned Sidebar (Downloads filters & folders) */}
        {sidebarOpen && section === "downloads" && (
          <aside className="flex h-full min-h-0 w-60 shrink-0 flex-col overflow-hidden border-r border-white/[0.06] bg-[#0F0F12]">
            <div className="flex h-16 shrink-0 items-center justify-between border-b border-white/[0.06] px-4">
              <span className="font-mono text-[12px] font-bold tracking-[0.22em] text-white">
                AVATARANA
              </span>
              <button
                type="button"
                onClick={() => setSidebarOpen(false)}
                title="Collapse sidebar"
                className="av-icon-btn h-8 w-8 border-transparent bg-transparent hover:bg-white/[0.06]"
              >
                <PanelLeftClose className="h-4 w-4" />
              </button>
            </div>

            <div className="min-h-0 flex-1 overflow-y-auto overscroll-contain px-3.5 py-4">
              <button
                type="button"
                onClick={() => setShowAddModal(true)}
                className="group mb-5 flex h-10 w-full items-center justify-between rounded-xl bg-white px-3.5 text-left text-[12.5px] font-semibold text-[#09090B] shadow-[0_2px_14px_rgba(255,255,255,0.12)] transition hover:bg-zinc-200"
              >
                <span className="flex items-center gap-2">
                  <Plus className="h-4 w-4 stroke-[2.5]" />
                  New download
                </span>
                <kbd className="rounded-md bg-black/10 px-1.5 py-0.5 font-sans text-[10px] font-semibold text-zinc-700">
                  {isMac ? "⌘N" : "^N"}
                </kbd>
              </button>

              <div className="mb-2 px-2 text-[10px] font-semibold uppercase tracking-[0.14em] text-zinc-500">
                Transfers
              </div>

              <div className="space-y-0.5">
                <SidebarItem
                  active={section === "downloads" && statusView === "all" && !selectedCategoryId}
                  icon={<Layers className="h-4 w-4" />}
                  label="All Downloads"
                  count={counts.all}
                  onClick={() =>
                    navigate({ section: "downloads", view: "all", categoryId: null })
                  }
                />
                <SidebarItem
                  active={section === "downloads" && statusView === "active"}
                  icon={<Play className="h-4 w-4" />}
                  label="Active"
                  count={counts.active}
                  onClick={() =>
                    navigate({ section: "downloads", view: "active", categoryId: null })
                  }
                />
                <SidebarItem
                  active={section === "downloads" && statusView === "queued"}
                  icon={<Clock className="h-4 w-4" />}
                  label="Queued"
                  count={counts.queued}
                  onClick={() =>
                    navigate({ section: "downloads", view: "queued", categoryId: null })
                  }
                />
                <SidebarItem
                  active={section === "downloads" && statusView === "paused"}
                  icon={<PauseCircle className="h-4 w-4" />}
                  label="Paused"
                  count={counts.paused}
                  onClick={() =>
                    navigate({ section: "downloads", view: "paused", categoryId: null })
                  }
                />
                <SidebarItem
                  active={section === "downloads" && statusView === "completed"}
                  icon={<CheckCircle2 className="h-4 w-4" />}
                  label="Completed"
                  count={counts.completed}
                  onClick={() =>
                    navigate({ section: "downloads", view: "completed", categoryId: null })
                  }
                />
                <SidebarItem
                  active={section === "downloads" && statusView === "failed"}
                  icon={<AlertTriangle className="h-4 w-4" />}
                  label="Failed"
                  count={counts.failed}
                  onClick={() =>
                    navigate({ section: "downloads", view: "failed", categoryId: null })
                  }
                />
              </div>

              <div className="my-4 border-t border-white/[0.06]" />

              <div className="mb-2 flex items-center justify-between px-2">
                <button
                  type="button"
                  onClick={() => setCategoriesExpanded((v) => !v)}
                  className="inline-flex items-center gap-1.5 text-[10px] font-semibold uppercase tracking-[0.14em] text-zinc-500 transition hover:text-zinc-300"
                >
                  {categoriesExpanded ? (
                    <ChevronDown className="h-3.5 w-3.5" />
                  ) : (
                    <ChevronRight className="h-3.5 w-3.5" />
                  )}
                  Folders
                </button>
                <button
                  type="button"
                  onClick={() => setShowCategoryModal(true)}
                  title="New Folder"
                  className="flex h-6 w-6 items-center justify-center rounded-lg text-zinc-500 transition hover:bg-white/[0.06] hover:text-white"
                >
                  <Plus className="h-3.5 w-3.5" />
                </button>
              </div>

              {categoriesExpanded && (
                <div className="space-y-0.5">
                  {categories.map((cat) => {
                    const count = downloads.filter((d) => d.categoryId === cat.id).length;
                    return (
                      <SidebarItem
                        key={cat.id}
                        active={section === "downloads" && selectedCategoryId === cat.id}
                        icon={<Folder className="h-4 w-4" />}
                        label={cat.name}
                        count={count}
                        onClick={() =>
                          navigate({
                            section: "downloads",
                            view: "all",
                            categoryId: cat.id,
                          })
                        }
                      />
                    );
                  })}
                </div>
              )}
            </div>
          </aside>
        )}

        {/* Main Content Workspace — fixed shell with independent inner scroll viewport */}
        <div className="relative flex h-full min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
          <header className="flex h-16 shrink-0 items-center justify-between gap-4 border-b border-white/[0.06] px-6">
            <div className="flex min-w-0 flex-1 items-center gap-2.5">
              {section === "downloads" && !sidebarOpen && (
                <button
                  type="button"
                  onClick={() => setSidebarOpen(true)}
                  title="Expand sidebar"
                  className="av-icon-btn h-9 w-9 border-transparent bg-transparent hover:bg-white/[0.06]"
                >
                  <PanelLeftOpen className="h-4 w-4" />
                </button>
              )}
              <div className="flex items-center gap-1">
                <button
                  type="button"
                  disabled={!canBack}
                  onClick={goBack}
                  title="Back"
                  className="av-icon-btn h-8 w-8 border-transparent bg-transparent disabled:opacity-25"
                >
                  <ArrowLeft className="h-4 w-4" />
                </button>
                <button
                  type="button"
                  disabled={!canForward}
                  onClick={goForward}
                  title="Forward"
                  className="av-icon-btn h-8 w-8 border-transparent bg-transparent disabled:opacity-25"
                >
                  <ArrowRight className="h-4 w-4" />
                </button>
              </div>

              {section === "downloads" ? (
                <div className="relative ml-1 w-full max-w-sm">
                  <Search className="pointer-events-none absolute left-3.5 top-1/2 h-4 w-4 -translate-y-1/2 text-zinc-500" />
                  <input
                    ref={searchInputRef}
                    type="text"
                    placeholder="Search downloads…"
                    value={search}
                    onChange={(e) => setSearch(e.target.value)}
                    className="av-input h-9 w-full pl-10 pr-14 text-xs placeholder:text-zinc-500"
                  />
                  <div className="pointer-events-none absolute right-2.5 top-1/2 flex -translate-y-1/2 items-center">
                    <kbd className="rounded-md bg-white/[0.07] px-1.5 py-0.5 text-[9.5px] font-medium text-zinc-400">
                      {isMac ? "⌘F" : "Ctrl F"}
                    </kbd>
                  </div>
                </div>
              ) : (
                <span className="ml-1 truncate text-[13px] font-medium text-zinc-300">
                  {breadcrumbLabel}
                </span>
              )}
            </div>

            <div className="flex shrink-0 items-center gap-2">
              {toastMsg && (
                <span className="rounded-full border border-white/20 bg-white/[0.09] px-3 py-1 text-[11px] font-medium text-white">
                  {toastMsg}
                </span>
              )}
              <button
                type="button"
                title={clipboardMonitor ? "Clipboard link detection active" : "Enable clipboard link detection"}
                onClick={() => {
                  const next = !clipboardMonitor;
                  setClipboardMonitor(next);
                  localStorage.setItem("avatarana.clipboard", String(next));
                  showToast(next ? "Clipboard monitor enabled." : "Clipboard monitor off.");
                }}
                className={`flex h-9 w-9 shrink-0 items-center justify-center rounded-xl border transition ${
                  clipboardMonitor
                    ? "border-white/35 bg-white text-[#09090B]"
                    : "border-white/[0.08] bg-[#1B1B20] text-zinc-400 hover:border-white/20 hover:text-white"
                }`}
              >
                <ClipboardCheck className="h-4 w-4" />
              </button>
              <button
                type="button"
                title={soundEnabled ? "Completion sound enabled" : "Enable completion sound"}
                onClick={() => {
                  const next = !soundEnabled;
                  setSoundEnabled(next);
                  localStorage.setItem("avatarana.sound", String(next));
                }}
                className={`flex h-9 w-9 shrink-0 items-center justify-center rounded-xl border transition ${
                  soundEnabled
                    ? "border-white/35 bg-white text-[#09090B]"
                    : "border-white/[0.08] bg-[#1B1B20] text-zinc-400 hover:border-white/20 hover:text-white"
                }`}
              >
                {soundEnabled ? <Volume2 className="h-4 w-4" /> : <VolumeX className="h-4 w-4" />}
              </button>
              <button
                type="button"
                title="Compact View"
                onClick={() => setMiniMode(true)}
                className="av-icon-btn h-9 w-9"
              >
                <Minimize2 className="h-4 w-4" />
              </button>
              <div className="hidden h-9 items-center gap-2 rounded-full border border-white/[0.08] bg-[#0D0D10] px-3.5 text-xs text-zinc-200 sm:flex">
                <span
                  className={`h-2 w-2 rounded-full ${
                    totalLiveSpeed > 0 ? "bg-emerald-400 animate-pulse" : "bg-zinc-600"
                  }`}
                />
                <span className="font-mono text-[11px] font-medium tabular-nums">
                  {formatSpeed(totalLiveSpeed)}
                </span>
              </div>
            </div>
          </header>

          {/* Pinned Workspace Title & Contextual Actions Bar */}
          <div className="flex shrink-0 flex-wrap items-center justify-between gap-3 border-b border-white/[0.05] px-6 py-4">
            <h1 className="text-[20px] font-semibold tracking-tight text-white">
              {breadcrumbLabel}
            </h1>

            {section === "downloads" && (
              <div className="flex flex-wrap items-center gap-2">
                {counts.active + counts.queued > 0 && (
                  <button
                    type="button"
                    onClick={() => void api.pauseAll().then(refreshAll)}
                    className="av-btn-secondary h-9 px-3.5 text-xs"
                  >
                    <Pause className="h-3.5 w-3.5" />
                    Pause all
                  </button>
                )}
                {counts.paused > 0 && (
                  <button
                    type="button"
                    onClick={() => void api.resumeAll().then(refreshAll)}
                    className="av-btn-secondary h-9 px-3.5 text-xs"
                  >
                    <Play className="h-3.5 w-3.5" />
                    Resume all
                  </button>
                )}
                <button
                  type="button"
                  onClick={() => setShowImportModal(true)}
                  className="av-btn-secondary h-9 px-3.5 text-xs"
                >
                  <FileUp className="h-3.5 w-3.5" />
                  Batch Import
                </button>
                <button
                  type="button"
                  onClick={() => setShowCategoryModal(true)}
                  className="av-btn-secondary h-9 px-3.5 text-xs"
                >
                  <FolderPlus className="h-3.5 w-3.5" />
                  New folder
                </button>
                <button
                  type="button"
                  onClick={() => setShowAddModal(true)}
                  className="av-btn-primary h-9 px-4 text-xs shadow-[0_2px_16px_rgba(255,255,255,0.14)]"
                >
                  <Plus className="h-3.5 w-3.5 stroke-[2.5]" />
                  Add download
                </button>
              </div>
            )}
          </div>

          {/* Independent Scrollable Viewport */}
          <main className="relative min-h-0 flex-1 overflow-y-auto overscroll-contain px-6 py-5">
            <div className="mx-auto w-full max-w-[1280px] space-y-5">
          {clipboardCandidate && (
            <div className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-white/20 bg-[#141419] px-4 py-2.5 text-xs">
              <div className="min-w-0 flex-1">
                <span className="font-semibold text-white">Copied link detected: </span>
                <span className="truncate font-mono text-zinc-300">{clipboardCandidate}</span>
              </div>
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  onClick={async () => {
                    const target = clipboardCandidate;
                    setClipboardCandidate(null);
                    if (target.toLowerCase().startsWith("magnet:")) {
                      await api.addTorrent(target, false);
                    } else {
                      await api.addDownload({ url: target, startImmediately: true });
                    }
                    await refreshAll();
                  }}
                  className="rounded-full bg-white px-3.5 py-1 text-[11px] font-semibold text-[#09090B]"
                >
                  Download
                </button>
                <button
                  type="button"
                  onClick={() => setClipboardCandidate(null)}
                  className="rounded-full border border-white/15 px-3 py-1 text-[11px] text-zinc-300 hover:text-white"
                >
                  Dismiss
                </button>
              </div>
            </div>
          )}

          {section === "downloads" && (
            <>
              <CategoryFolderCards
                categories={categories}
                downloads={downloads}
                selectedCategoryId={selectedCategoryId}
                onSelectCategory={(catId) =>
                  navigate({ section: "downloads", view: statusView, categoryId: catId })
                }
              />

              <DownloadsTable
                downloads={filteredDownloads}
                selectedId={inspectorDetail?.download.id ?? null}
                sortKey={sortKey}
                sortDir={sortDir}
                onSort={handleSort}
                onSelect={(dl) => void openInspector(dl)}
                onPause={(id) => void api.pauseDownload(id).then(refreshAll)}
                onResume={(id) => void api.resumeDownload(id).then(refreshAll)}
                onRetry={(id) => void api.retryDownload(id).then(refreshAll)}
                onCancel={(id) => void api.cancelDownload(id).then(refreshAll)}
                onRemoveClick={(dl) => setRemoveTarget(dl)}
                onOpenFolder={(id) => void api.openContainingFolder(id)}
                onOpenMini={(id) => void api.openMiniDownload(id)}
              />
            </>
          )}

          {section === "queues" && (
            <QueuesView
              queues={queues}
              onCreate={async (req) => {
                await api.createQueue(req);
                await refreshAll();
              }}
              onStart={async (id) => {
                await api.startQueue(id);
                await refreshAll();
              }}
              onStop={async (id) => {
                await api.stopQueue(id);
                await refreshAll();
              }}
              onDelete={async (id) => {
                await api.deleteQueue(id);
                await refreshAll();
              }}
            />
          )}

          {section === "media" && (
            <MediaGrabberView
              onProbe={async (url) => api.probeMedia(url)}
              onDownload={async (assetId, formatId, clipStart, clipEnd) => {
                const out = await api.downloadMedia(
                  assetId,
                  formatId,
                  undefined,
                  clipStart,
                  clipEnd
                );
                await refreshAll();
                return out;
              }}
            />
          )}

          {section === "crawler" && (
            <CrawlerView
              jobs={crawlJobs}
              activeDetail={activeCrawlDetail}
              onStartCrawl={async (req) => {
                const job = await api.startCrawl(req);
                await refreshAll();
                const det = await api.getCrawlDetail(job.id);
                setActiveCrawlDetail(det);
              }}
              onSelectJob={async (jobId) => {
                const det = await api.getCrawlDetail(jobId);
                setActiveCrawlDetail(det);
              }}
              onQueueSelected={async (jobId, urlIds) => {
                const queued = await api.queueCrawlUrls(jobId, urlIds);
                showToast(`Added ${queued.length} download(s).`);
                await refreshAll();
                const det = await api.getCrawlDetail(jobId);
                setActiveCrawlDetail(det);
              }}
              onDeleteJob={async (jobId) => {
                await api.deleteCrawlJob(jobId);
                if (activeCrawlDetail?.job.id === jobId) {
                  setActiveCrawlDetail(null);
                }
                await refreshAll();
              }}
              onClearJobs={async () => {
                await api.clearCrawlJobs();
                setActiveCrawlDetail(null);
                await refreshAll();
              }}
            />
          )}

          {section === "torrents" && (
            <TorrentsView
              torrents={torrents}
              onAdd={async (source, sequential) => {
                await api.addTorrent(source, sequential);
                await refreshAll();
              }}
              onPause={async (id) => {
                await api.pauseTorrent(id);
                await refreshAll();
              }}
              onResume={async (id) => {
                await api.resumeTorrent(id);
                await refreshAll();
              }}
              onRemove={async (id) => {
                await api.removeTorrent(id);
                await refreshAll();
              }}
            />
          )}

          {section === "tools" && (
            <ToolsView
              onExpandBatch={(p) => api.expandBatchUrls(p)}
              onQueueBatch={async (p) => {
                const added = await api.queueBatchPattern(p);
                await refreshAll();
                return added.length;
              }}
              onPeekZip={(u) => api.peekRemoteZip(u)}
              onAddZipDownload={async (u) => {
                await api.addDownload({ url: u, startImmediately: true });
                await refreshAll();
              }}
              onProbeHf={(repo, mirror, tok) => api.probeHuggingfaceModel(repo, mirror, tok)}
              onQueueHfFiles={async (files) => {
                const added = await api.queueHuggingfaceFiles(files);
                await refreshAll();
                return added.length;
              }}
            />
          )}

          {section === "stats" && (
            <StatisticsView
              downloads={downloads}
              categories={categories}
              status={appStatus}
              speedHistory={speedHistory}
            />
          )}

          {section === "settings" && settings && (
            <SettingsView
              settings={settings}
              categories={categories}
              queues={queues}
              tokens={apiTokens}
              plugins={plugins}
              soundEnabled={soundEnabled}
              clipboardMonitor={clipboardMonitor}
              onToggleSound={(next) => {
                setSoundEnabled(next);
                localStorage.setItem("avatarana.sound", String(next));
              }}
              onToggleClipboard={(next) => {
                setClipboardMonitor(next);
                localStorage.setItem("avatarana.clipboard", String(next));
              }}
              onSave={async (patch) => {
                const updated = await api.updateSettings(patch);
                setSettings(updated);
                await refreshAll();
              }}
              onUpdateCategoryDir={async (categoryId, defaultDir) => {
                await api.updateCategoryDir(categoryId, defaultDir);
                await refreshAll();
              }}
              onOpenQueues={() =>
                navigate({ section: "queues", view: statusView, categoryId: null })
              }
              onExportJson={handleExport}
              onCreateToken={async (name, scopes) => {
                const res = await api.createApiToken(name, scopes);
                await refreshAll();
                return res;
              }}
              onRevokeToken={async (id) => {
                await api.revokeApiToken(id);
                await refreshAll();
              }}
              onInstallPlugin={async (name, ver, desc, path, caps) => {
                await api.installPlugin(name, ver, desc, path, caps);
                await refreshAll();
              }}
              onTogglePlugin={async (id, enabled) => {
                await api.setPluginEnabled(id, enabled);
                await refreshAll();
              }}
              onRemovePlugin={async (id) => {
                await api.removePlugin(id);
                await refreshAll();
              }}
            />
          )}
            </div>
          </main>
        </div>
      </div>

      <InspectorDrawer
        detail={inspectorDetail}
        onClose={() => setInspectorDetail(null)}
        onPause={(id) => void api.pauseDownload(id).then(refreshAll)}
        onResume={(id) => void api.resumeDownload(id).then(refreshAll)}
        onRetry={(id) => void api.retryDownload(id).then(refreshAll)}
        onOpenFolder={(id) => void api.openContainingFolder(id)}
      />

      {(showAddModal || incomingPrompt !== null) && (
        <AddDownloadModal
          key={incomingPrompt?.promptId ?? "manual-add"}
          categories={categories}
          defaultSegments={settings?.defaultSegments ?? 8}
          defaultConflictPolicy={settings?.conflictPolicy ?? "rename"}
          initialPrompt={incomingPrompt}
          onClose={() => {
            setShowAddModal(false);
            setIncomingPrompt(null);
          }}
          onSubmit={async (req) => {
            await api.addDownload(req);
            await refreshAll();
          }}
        />
      )}

      {showImportModal && (
        <ImportUrlsModal
          onClose={() => setShowImportModal(false)}
          onSubmit={async (urls) => {
            const added = await api.importUrls(urls);
            showToast(`Added ${added.length} download(s).`);
            await refreshAll();
          }}
        />
      )}

      {showCategoryModal && (
        <NewCategoryModal
          onClose={() => setShowCategoryModal(false)}
          onSubmit={async (req) => {
            await api.createCategory(req);
            await refreshAll();
          }}
        />
      )}

      {removeTarget && (
        <RemoveConfirmModal
          download={removeTarget}
          onClose={() => setRemoveTarget(null)}
          onConfirm={async (deleteFile) => {
            await api.removeDownload(removeTarget.id, deleteFile);
            if (inspectorDetail?.download.id === removeTarget.id) {
              setInspectorDetail(null);
            }
            await refreshAll();
          }}
        />
      )}
    </div>
  );
}

function RailButton({
  active,
  label,
  title,
  onClick,
  children,
}: {
  active: boolean;
  label: string;
  title: string;
  onClick: () => void;
  children: React.ReactNode;
}) {
  return (
    <button
      type="button"
      title={title}
      aria-label={title}
      onClick={onClick}
      className="group flex w-full flex-col items-center justify-center gap-1 py-1 text-center transition"
    >
      <span
        className={`flex h-10 w-10 items-center justify-center rounded-2xl transition ${
          active
            ? "bg-white text-[#09090B] shadow-[0_0_20px_rgba(255,255,255,0.18)]"
            : "text-zinc-500 group-hover:bg-white/[0.06] group-hover:text-zinc-100"
        }`}
      >
        {children}
      </span>
      <span
        className={`text-[9px] font-semibold uppercase tracking-[0.09em] transition ${
          active ? "text-white" : "text-zinc-500 group-hover:text-zinc-300"
        }`}
      >
        {label}
      </span>
    </button>
  );
}

function SidebarItem({
  active,
  icon,
  label,
  count,
  onClick,
}: {
  active: boolean;
  icon: React.ReactNode;
  label: string;
  count: number;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      className={`flex h-9 w-full items-center justify-between rounded-xl px-2.5 text-[12.5px] transition ${
        active
          ? "bg-white/[0.10] font-medium text-white shadow-[inset_0_1px_0_rgba(255,255,255,0.06)]"
          : "text-zinc-400 hover:bg-white/[0.04] hover:text-zinc-200"
      }`}
    >
      <span className="flex min-w-0 items-center gap-2.5">
        <span
          className={`flex h-5 w-5 shrink-0 items-center justify-center ${
            active ? "text-white" : "text-zinc-500"
          }`}
        >
          {icon}
        </span>
        <span className="truncate">{label}</span>
      </span>
      <span
        className={`ml-2 shrink-0 rounded-full px-1.5 py-0.5 text-[10px] font-medium tabular-nums ${
          active ? "bg-white/[0.10] text-zinc-200" : "text-zinc-600"
        }`}
      >
        {count}
      </span>
    </button>
  );
}
