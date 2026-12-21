import { useCallback, useEffect, useState } from "react";
import {
  AlertTriangle,
  Bell,
  CheckCircle2,
  ChevronDown,
  ChevronRight,
  Chrome,
  Download as DownloadIcon,
  FileCog,
  Film,
  FolderOpen,
  Info,
  Instagram,
  ListOrdered,
  Magnet,
  Network,
  RefreshCw,
  RotateCcw,
  Save,
  Settings as SettingsIcon,
  ShieldCheck,
  Sliders,
  Sparkles,
  Trash2,
} from "lucide-react";
import { api } from "../lib/tauri";
import type {
  ApiScope,
  ApiTokenRecord,
  AppSettings,
  BrowserIntegrationReport,
  Category,
  ConflictPolicy,
  CreatedApiToken,
  ExternalToolsStatus,
  PerformanceProfile,
  PluginCapability,
  PluginRecord,
  Queue,
  UpdateSettingsRequest,
} from "../types";
import { IntegrationsView } from "./IntegrationsView";
import {
  AutomationPanel,
  BrowserInterceptionPanel,
  ConnectionSpeedPanel,
  FileHandlingPanel,
  FilesExtrasPanel,
  GeneralExtraToggles,
  InstagramSettingsPanel,
  MaintenancePanel,
  NightModePanel,
  NotificationsPanel,
  ProxyNetworkPanel,
  ToggleSwitch,
  TorrentsSettingsPanel,
} from "./SettingsPanels";

type SettingsTab =
  | "general"
  | "downloads"
  | "files"
  | "file_handling"
  | "browsers"
  | "proxy"
  | "media"
  | "instagram"
  | "automation"
  | "scheduler"
  | "torrents"
  | "notifications"
  | "advanced"
  | "about";

const DEFAULT_EXT_ID = "ahibigeaehglcmkelnhbafchppenbahp";

export function SettingsView({
  settings,
  categories,
  queues,
  tokens,
  plugins,
  soundEnabled,
  clipboardMonitor,
  onToggleSound,
  onToggleClipboard,
  onSave,
  onUpdateCategoryDir,
  onOpenQueues,
  onExportJson,
  onCreateToken,
  onRevokeToken,
  onInstallPlugin,
  onTogglePlugin,
  onRemovePlugin,
}: {
  settings: AppSettings;
  categories: Category[];
  queues: Queue[];
  tokens: ApiTokenRecord[];
  plugins: PluginRecord[];
  soundEnabled: boolean;
  clipboardMonitor: boolean;
  onToggleSound: (enabled: boolean) => void;
  onToggleClipboard: (enabled: boolean) => void;
  onSave: (patch: UpdateSettingsRequest) => Promise<void>;
  onUpdateCategoryDir: (categoryId: string, defaultDir: string) => Promise<void>;
  onOpenQueues: () => void;
  onExportJson: () => Promise<void>;
  onCreateToken: (name: string, scopes: ApiScope[]) => Promise<CreatedApiToken>;
  onRevokeToken: (id: string) => Promise<void>;
  onInstallPlugin: (
    name: string,
    version: string,
    description: string,
    wasmPath: string,
    capabilities: PluginCapability[]
  ) => Promise<void>;
  onTogglePlugin: (id: string, enabled: boolean) => Promise<void>;
  onRemovePlugin: (id: string) => Promise<void>;
}) {
  const [tab, setTab] = useState<SettingsTab>("general");

  const [defaultOutputDir, setDefaultOutputDir] = useState(
    settings.defaultOutputDir
  );
  const [maxConcurrentDownloads, setMaxConcurrentDownloads] = useState(
    settings.maxConcurrentDownloads
  );
  const [defaultSegments, setDefaultSegments] = useState(
    settings.defaultSegments
  );
  const [maxSpeedKbps, setMaxSpeedKbps] = useState(
    Math.round(settings.maxSpeedBps / 1024)
  );
  const [conflictPolicy, setConflictPolicy] = useState<ConflictPolicy>(
    settings.conflictPolicy
  );
  const [autoResumeOnStartup, setAutoResumeOnStartup] = useState(
    settings.autoResumeOnStartup
  );
  const [maxRetries, setMaxRetries] = useState(settings.maxRetries);
  const [autoOptimizeSpeed, setAutoOptimizeSpeed] = useState(
    settings.autoOptimizeSpeed ?? true
  );
  const [maxGlobalConnections, setMaxGlobalConnections] = useState(
    settings.maxGlobalConnections ?? 64
  );
  const [minSegmentKb, setMinSegmentKb] = useState(
    Math.round((settings.minSegmentSizeBytes ?? 512 * 1024) / 1024)
  );
  const [diskBufferKb, setDiskBufferKb] = useState(
    Math.round((settings.diskBufferBytes ?? 512 * 1024) / 1024)
  );
  const [performanceProfile, setPerformanceProfile] =
    useState<PerformanceProfile>(settings.performanceProfile ?? "balanced");
  const [showMiniWindow, setShowMiniWindow] = useState(
    settings.showMiniWindow ?? true
  );
  const [catDirs, setCatDirs] = useState<Record<string, string>>(() =>
    Object.fromEntries(categories.map((c) => [c.id, c.defaultDir]))
  );
  const [savingCatId, setSavingCatId] = useState<string | null>(null);

  const [saving, setSaving] = useState(false);
  const [statusMsg, setStatusMsg] = useState<string | null>(null);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [confirmReset, setConfirmReset] = useState(false);

  // Browser integration & launch-at-login state
  const [browserReport, setBrowserReport] =
    useState<BrowserIntegrationReport | null>(null);
  const [browserBusy, setBrowserBusy] = useState(false);
  const [extId, setExtId] = useState(DEFAULT_EXT_ID);
  const [showCustomExtId, setShowCustomExtId] = useState(false);
  const [launchAtLogin, setLaunchAtLogin] = useState(false);
  const [confirmUnregister, setConfirmUnregister] = useState(false);

  // Media capture external tools state
  const [toolsStatus, setToolsStatus] = useState<ExternalToolsStatus | null>(
    null
  );
  const [installingTools, setInstallingTools] = useState(false);

  const refreshBrowserAndTools = useCallback(async () => {
    try {
      const [rep, tools] = await Promise.all([
        api.getBrowserIntegrationReport(),
        api.externalToolsStatus(),
      ]);
      setBrowserReport(rep);
      setLaunchAtLogin(rep.launchAtLoginEnabled);
      setToolsStatus(tools);
    } catch (err: unknown) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    }
  }, []);

  useEffect(() => {
    void refreshBrowserAndTools();
  }, [refreshBrowserAndTools]);

  useEffect(() => {
    setDefaultOutputDir(settings.defaultOutputDir);
    setMaxConcurrentDownloads(settings.maxConcurrentDownloads);
    setDefaultSegments(settings.defaultSegments);
    setMaxSpeedKbps(Math.round(settings.maxSpeedBps / 1024));
    setConflictPolicy(settings.conflictPolicy);
    setAutoResumeOnStartup(settings.autoResumeOnStartup);
    setMaxRetries(settings.maxRetries);
    setAutoOptimizeSpeed(settings.autoOptimizeSpeed ?? true);
    setMaxGlobalConnections(settings.maxGlobalConnections ?? 64);
    setMinSegmentKb(Math.round((settings.minSegmentSizeBytes ?? 512 * 1024) / 1024));
    setDiskBufferKb(Math.round((settings.diskBufferBytes ?? 512 * 1024) / 1024));
    setPerformanceProfile(settings.performanceProfile ?? "balanced");
    setShowMiniWindow(settings.showMiniWindow ?? true);
  }, [settings]);

  useEffect(() => {
    setCatDirs(Object.fromEntries(categories.map((c) => [c.id, c.defaultDir])));
  }, [categories]);

  const handleSaveSettings = async (e: React.FormEvent) => {
    e.preventDefault();
    setSaving(true);
    setStatusMsg(null);
    setErrorMsg(null);
    try {
      await onSave({
        defaultOutputDir: defaultOutputDir.trim(),
        maxConcurrentDownloads: Math.min(16, Math.max(1, maxConcurrentDownloads)),
        defaultSegments: Math.min(32, Math.max(1, defaultSegments)),
        minSegmentSizeBytes: Math.max(64, minSegmentKb) * 1024,
        maxSpeedBps: Math.max(0, maxSpeedKbps) * 1024,
        conflictPolicy,
        autoResumeOnStartup,
        maxRetries: Math.min(20, Math.max(0, maxRetries)),
        autoOptimizeSpeed,
        maxGlobalConnections: Math.min(128, Math.max(4, maxGlobalConnections)),
        diskBufferBytes: Math.min(4096, Math.max(64, diskBufferKb)) * 1024,
        performanceProfile,
        showMiniWindow,
      });
      setStatusMsg("Preferences saved.");
    } catch (err: unknown) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setSaving(false);
    }
  };

  const handleToggleLaunchAtLogin = async (next: boolean) => {
    setErrorMsg(null);
    try {
      const applied = await api.setLaunchAtLogin(next);
      setLaunchAtLogin(applied);
      setStatusMsg(
        applied
          ? "Launch at Windows sign-in enabled."
          : "Launch at Windows sign-in disabled."
      );
    } catch (err: unknown) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    }
  };

  const handleRepairBrowsers = async (e?: React.FormEvent) => {
    if (e) e.preventDefault();
    setBrowserBusy(true);
    setErrorMsg(null);
    setStatusMsg(null);
    try {
      const rep = await api.repairBrowserIntegration(extId.trim() || undefined);
      setBrowserReport(rep);
      setStatusMsg(
        rep.hostPingOk
          ? "Connected Chrome, Brave, Edge, Opera GX, and Firefox."
          : "Browser manifests updated."
      );
    } catch (err: unknown) {
      setErrorMsg(
        typeof err === "object" && err && "message" in err
          ? String((err as { message: unknown }).message)
          : String(err)
      );
    } finally {
      setBrowserBusy(false);
    }
  };

  const handleOpenExtensionFolder = async (browserId: string) => {
    setErrorMsg(null);
    try {
      await api.openBrowserExtensionFolder(browserId);
    } catch (err: unknown) {
      setErrorMsg(
        typeof err === "object" && err && "message" in err
          ? String((err as { message: unknown }).message)
          : String(err)
      );
    }
  };

  const handleUnregisterBrowsers = async () => {
    setBrowserBusy(true);
    setErrorMsg(null);
    setStatusMsg(null);
    try {
      const rep = await api.unregisterBrowserIntegration();
      setBrowserReport(rep);
      setConfirmUnregister(false);
      setStatusMsg("Disconnected browser integrations. Your downloads remain untouched.");
    } catch (err: unknown) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setBrowserBusy(false);
    }
  };

  const handleInstallTools = async () => {
    setInstallingTools(true);
    setErrorMsg(null);
    setStatusMsg(null);
    try {
      const res = await api.installExternalMediaTools();
      setToolsStatus(res);
      setStatusMsg("High-definition media engine installed and ready.");
    } catch (err: unknown) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setInstallingTools(false);
    }
  };

  const handleResetDefaults = async () => {
    setSaving(true);
    setErrorMsg(null);
    try {
      await onSave({
        maxConcurrentDownloads: 4,
        defaultSegments: 16,
        minSegmentSizeBytes: 512 * 1024,
        maxSpeedBps: 0,
        conflictPolicy: "rename",
        autoResumeOnStartup: true,
        maxRetries: 4,
        autoOptimizeSpeed: true,
        maxGlobalConnections: 64,
        diskBufferBytes: 512 * 1024,
        performanceProfile: "balanced",
        showMiniWindow: true,
      });
      setConfirmReset(false);
      setStatusMsg("Restored default settings.");
    } catch (err: unknown) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setSaving(false);
    }
  };

  const navItems: Array<{ id: SettingsTab; label: string; icon: React.ReactNode }> = [
    { id: "general", label: "General", icon: <SettingsIcon className="h-3.5 w-3.5" /> },
    { id: "downloads", label: "Connection & Speed", icon: <DownloadIcon className="h-3.5 w-3.5" /> },
    { id: "files", label: "Files & Folders", icon: <FolderOpen className="h-3.5 w-3.5" /> },
    { id: "file_handling", label: "File Handling", icon: <FileCog className="h-3.5 w-3.5" /> },
    { id: "browsers", label: "Browser Integration", icon: <Chrome className="h-3.5 w-3.5" /> },
    { id: "proxy", label: "Proxy & Network", icon: <Network className="h-3.5 w-3.5" /> },
    { id: "media", label: "Media Capture", icon: <Film className="h-3.5 w-3.5" /> },
    { id: "instagram", label: "Instagram Downloader", icon: <Instagram className="h-3.5 w-3.5" /> },
    { id: "automation", label: "Automation", icon: <Sparkles className="h-3.5 w-3.5" /> },
    { id: "scheduler", label: "Scheduler & Queues", icon: <ListOrdered className="h-3.5 w-3.5" /> },
    { id: "torrents", label: "Torrents", icon: <Magnet className="h-3.5 w-3.5" /> },
    { id: "notifications", label: "Notifications", icon: <Bell className="h-3.5 w-3.5" /> },
    { id: "advanced", label: "Advanced & Backup", icon: <Sliders className="h-3.5 w-3.5" /> },
    { id: "about", label: "About", icon: <Info className="h-3.5 w-3.5" /> },
  ];

  return (
    <div className="flex flex-col gap-5 text-xs lg:flex-row lg:items-start">
      {/* Pinned Section Rail */}
      <nav
        aria-label="Settings sections"
        className="av-card flex shrink-0 flex-row flex-wrap gap-1 p-2 lg:sticky lg:top-0 lg:w-56 lg:flex-col"
      >
        {navItems.map((item) => {
          const active = tab === item.id;
          return (
            <button
              key={item.id}
              type="button"
              onClick={() => {
                setTab(item.id);
                setStatusMsg(null);
                setErrorMsg(null);
              }}
              className={`flex h-9 items-center gap-2.5 rounded-xl px-3 text-left font-medium transition ${
                active
                  ? "bg-white text-[#09090B]"
                  : "text-zinc-400 hover:bg-white/[0.05] hover:text-white"
              }`}
            >
              <span className="flex h-5 w-5 shrink-0 items-center justify-center">
                {item.icon}
              </span>
              <span className="truncate">{item.label}</span>
            </button>
          );
        })}
      </nav>

      {/* Active Section Panel */}
      <div className="min-w-0 flex-1 space-y-4">
        {errorMsg && (
          <div className="rounded-xl border border-rose-500/30 bg-rose-500/10 px-4 py-2.5 text-rose-200">
            {errorMsg}
          </div>
        )}
        {statusMsg && (
          <div className="rounded-xl border border-emerald-400/30 bg-emerald-500/10 px-4 py-2.5 text-emerald-200">
            {statusMsg}
          </div>
        )}

        {tab === "general" && (
          <form
            onSubmit={handleSaveSettings}
            className="space-y-4 rounded-2xl border border-white/[0.08] bg-[#111115] p-5"
          >
            <div>
              <h2 className="text-sm font-semibold text-white">General</h2>
              <p className="mt-0.5 text-zinc-400">
                Default save folder, notifications, and startup preferences.
              </p>
            </div>

            <div>
              <label
                htmlFor="default-output-dir"
                className="mb-1.5 block font-medium text-zinc-300"
              >
                Default Download Folder
              </label>
              <div className="flex gap-2">
                <input
                  id="default-output-dir"
                  type="text"
                  required
                  value={defaultOutputDir}
                  onChange={(e) => setDefaultOutputDir(e.target.value)}
                  className="av-input h-10 flex-1 px-3.5"
                />
                <button
                  type="button"
                  onClick={() => {
                    void api
                      .pickFolder(defaultOutputDir)
                      .then((picked) => {
                        if (picked) {
                          void api
                            .validateWritableDir(picked)
                            .then((validated) => {
                              setDefaultOutputDir(validated);
                              setErrorMsg(null);
                              setStatusMsg(`Selected writable folder: ${validated}`);
                            })
                            .catch((err) =>
                              setErrorMsg(
                                typeof err === "object" && err && "message" in err
                                  ? String((err as { message: unknown }).message)
                                  : String(err)
                              )
                            );
                        }
                      })
                      .catch((err) =>
                        setErrorMsg(
                          err instanceof Error ? err.message : String(err)
                        )
                      );
                  }}
                  className="av-btn-secondary h-10 shrink-0 px-3.5 text-xs"
                >
                  <FolderOpen className="h-3.5 w-3.5" />
                  Browse…
                </button>
                <button
                  type="button"
                  title="Reset to default Downloads folder"
                  onClick={() => {
                    void api
                      .defaultDownloadDir()
                      .then((dir) => {
                        setDefaultOutputDir(dir);
                        setStatusMsg(`Reset to default folder: ${dir} (click Save Changes to apply).`);
                      })
                      .catch((err) =>
                        setErrorMsg(
                          err instanceof Error ? err.message : String(err)
                        )
                      );
                  }}
                  className="av-btn-secondary h-10 shrink-0 px-3 text-xs"
                >
                  <RotateCcw className="h-3.5 w-3.5" />
                </button>
              </div>
              <p className="mt-1 text-[11px] text-zinc-500">
                Missing folders are created automatically when saved. Default category subfolders move with this path.
              </p>
            </div>

            <div className="space-y-2.5 rounded-xl border border-white/[0.06] bg-[#09090C] p-3.5">
              <div>
                <h3 className="text-xs font-semibold text-white">
                  Category Download Folders
                </h3>
                <p className="mt-0.5 text-[11px] text-zinc-500">
                  Set custom folders for Videos, Music, Documents, Archives, Programs, and Other.
                </p>
              </div>
              <div className="space-y-2">
                {categories.map((cat) => (
                  <div
                    key={cat.id}
                    className="flex flex-wrap items-center gap-2 sm:flex-nowrap"
                  >
                    <span className="w-24 shrink-0 truncate font-medium text-zinc-200">
                      {cat.name}
                    </span>
                    <input
                      type="text"
                      value={catDirs[cat.id] ?? cat.defaultDir}
                      onChange={(e) =>
                        setCatDirs((prev) => ({
                          ...prev,
                          [cat.id]: e.target.value,
                        }))
                      }
                      className="av-input h-9 min-w-[180px] flex-1 px-3 text-[11.5px]"
                    />
                    <button
                      type="button"
                      onClick={() => {
                        void api
                          .pickFolder(catDirs[cat.id] ?? cat.defaultDir)
                          .then((picked) => {
                            if (picked) {
                              setCatDirs((prev) => ({
                                ...prev,
                                [cat.id]: picked,
                              }));
                            }
                          })
                          .catch((err) =>
                            setErrorMsg(
                              err instanceof Error ? err.message : String(err)
                            )
                          );
                      }}
                      className="av-btn-secondary h-9 shrink-0 px-3 text-[11px]"
                    >
                      <FolderOpen className="h-3.5 w-3.5" />
                      Browse
                    </button>
                    <button
                      type="button"
                      disabled={savingCatId === cat.id}
                      onClick={async () => {
                        const target = (catDirs[cat.id] ?? cat.defaultDir).trim();
                        if (!target) return;
                        setSavingCatId(cat.id);
                        setErrorMsg(null);
                        try {
                          await onUpdateCategoryDir(cat.id, target);
                          setStatusMsg(`${cat.name} folder updated (created if missing).`);
                        } catch (err: unknown) {
                          setErrorMsg(
                            err instanceof Error ? err.message : String(err)
                          );
                        } finally {
                          setSavingCatId(null);
                        }
                      }}
                      className="av-btn-primary h-9 shrink-0 px-3 text-[11px]"
                    >
                      {savingCatId === cat.id ? "Saving…" : "Save"}
                    </button>
                  </div>
                ))}
              </div>
            </div>

            <div className="space-y-2.5 pt-1">
              <div
                onClick={() => onToggleSound(!soundEnabled)}
                className="flex cursor-pointer items-center justify-between rounded-xl border border-white/[0.06] bg-[#09090C] px-4 py-3 text-zinc-200 transition hover:border-white/[0.12]"
              >
                <span>Play sound when a download finishes</span>
                <ToggleSwitch
                  checked={soundEnabled}
                  onChange={(v) => onToggleSound(v)}
                  ariaLabel="Play sound when a download finishes"
                />
              </div>

              <div
                onClick={() => onToggleClipboard(!clipboardMonitor)}
                className="flex cursor-pointer items-center justify-between rounded-xl border border-white/[0.06] bg-[#09090C] px-4 py-3 text-zinc-200 transition hover:border-white/[0.12]"
              >
                <span>Detect copied download links from clipboard</span>
                <ToggleSwitch
                  checked={clipboardMonitor}
                  onChange={(v) => onToggleClipboard(v)}
                  ariaLabel="Detect copied download links from clipboard"
                />
              </div>

              <div
                onClick={() => {
                  const next = !showMiniWindow;
                  setShowMiniWindow(next);
                  void onSave({ showMiniWindow: next }).then(() =>
                    setStatusMsg(
                      next
                        ? "Mini download popup window enabled."
                        : "Mini download popup window turned off."
                    )
                  );
                }}
                className="flex cursor-pointer items-center justify-between rounded-xl border border-white/[0.06] bg-[#09090C] px-4 py-3 text-zinc-200 transition hover:border-white/[0.12]"
              >
                <div>
                  <div className="font-medium text-zinc-100">
                    Show mini download popup window automatically
                  </div>
                  <div className="text-[11px] text-zinc-500">
                    Pop up the compact multi-stream window when a download starts or completes (can also be re-enabled here anytime)
                  </div>
                </div>
                <ToggleSwitch
                  checked={showMiniWindow}
                  onChange={(next) => {
                    setShowMiniWindow(next);
                    void onSave({ showMiniWindow: next }).then(() =>
                      setStatusMsg(
                        next
                          ? "Mini download popup window enabled."
                          : "Mini download popup window turned off."
                      )
                    );
                  }}
                  ariaLabel="Show mini download popup window automatically"
                />
              </div>

              <div
                onClick={() => void handleToggleLaunchAtLogin(!launchAtLogin)}
                className="flex cursor-pointer items-center justify-between rounded-xl border border-white/[0.06] bg-[#09090C] px-4 py-3 text-zinc-200 transition hover:border-white/[0.12]"
              >
                <div>
                  <div className="font-medium text-zinc-100">
                    Start quietly in background when Windows starts
                  </div>
                  <div className="text-[11px] text-zinc-500">
                    Keeps instant browser download popups ready without opening the main window
                  </div>
                </div>
                <ToggleSwitch
                  checked={launchAtLogin}
                  onChange={(next) => void handleToggleLaunchAtLogin(next)}
                  ariaLabel="Start quietly in background when Windows starts"
                />
              </div>

              <GeneralExtraToggles
                settings={settings}
                onSave={onSave}
                onStatus={(m) => setStatusMsg(m)}
                onError={(m) => setErrorMsg(m)}
              />
            </div>

            <div className="flex justify-end pt-2">
              <button
                type="submit"
                disabled={saving}
                className="inline-flex items-center gap-2 rounded-full bg-white px-5 py-2 font-semibold text-[#09090B] transition hover:bg-zinc-200 disabled:opacity-60"
              >
                <Save className="h-3.5 w-3.5" />
                {saving ? "Saving…" : "Save Changes"}
              </button>
            </div>
          </form>
        )}

        {tab === "downloads" && (
          <form
            onSubmit={handleSaveSettings}
            className="space-y-4 rounded-2xl border border-white/[0.08] bg-[#111115] p-5"
          >
            <div>
              <h2 className="text-sm font-semibold text-white">Downloads</h2>
              <p className="mt-0.5 text-zinc-400">
                Adaptive speed optimization, connection limits, buffering, and duplicate handling.
              </p>
            </div>

            <div
              onClick={() => setAutoOptimizeSpeed(!autoOptimizeSpeed)}
              className="flex cursor-pointer items-center justify-between rounded-xl border border-white/[0.08] bg-[#09090C] px-4 py-3 text-zinc-200 transition hover:border-white/[0.14]"
            >
              <div>
                <div className="font-semibold text-white">Automatic Speed Optimization</div>
                <div className="text-[11px] text-zinc-500">
                  Dynamically scales connections per file based on measured throughput and disk speed
                </div>
              </div>
              <ToggleSwitch
                checked={autoOptimizeSpeed}
                onChange={setAutoOptimizeSpeed}
                ariaLabel="Automatic Speed Optimization"
              />
            </div>

            <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
              <div>
                <label className="mb-1.5 block font-medium text-zinc-300">
                  Performance Profile
                </label>
                <select
                  value={performanceProfile}
                  onChange={(e) =>
                    setPerformanceProfile(e.target.value as PerformanceProfile)
                  }
                  className="w-full rounded-xl border border-white/[0.10] bg-[#09090C] px-3.5 py-2.5 text-zinc-100 outline-none focus:border-white/45"
                >
                  <option value="conservative">Conservative (low CPU &amp; bandwidth footprint)</option>
                  <option value="balanced">Balanced (Recommended)</option>
                  <option value="aggressive">Aggressive (maximum link saturation)</option>
                </select>
              </div>

              <div>
                <label className="mb-1.5 block font-medium text-zinc-300">
                  Simultaneous Downloads
                </label>
                <input
                  type="number"
                  min={1}
                  max={16}
                  value={maxConcurrentDownloads}
                  onChange={(e) =>
                    setMaxConcurrentDownloads(Number(e.target.value) || 1)
                  }
                  className="w-full rounded-xl border border-white/[0.10] bg-[#09090C] px-3.5 py-2.5 text-zinc-100 outline-none focus:border-white/45"
                />
              </div>

              <div>
                <label className="mb-1.5 block font-medium text-zinc-300">
                  Max Connections per Download (1–32)
                </label>
                <input
                  type="number"
                  min={1}
                  max={32}
                  value={defaultSegments}
                  onChange={(e) =>
                    setDefaultSegments(Number(e.target.value) || 1)
                  }
                  className="w-full rounded-xl border border-white/[0.10] bg-[#09090C] px-3.5 py-2.5 text-zinc-100 outline-none focus:border-white/45"
                />
              </div>

              <div>
                <label className="mb-1.5 block font-medium text-zinc-300">
                  Max Global Connections (4–128)
                </label>
                <input
                  type="number"
                  min={4}
                  max={128}
                  value={maxGlobalConnections}
                  onChange={(e) =>
                    setMaxGlobalConnections(Number(e.target.value) || 4)
                  }
                  className="w-full rounded-xl border border-white/[0.10] bg-[#09090C] px-3.5 py-2.5 text-zinc-100 outline-none focus:border-white/45"
                />
              </div>

              <div>
                <label className="mb-1.5 block font-medium text-zinc-300">
                  Segment Size Floor (KB)
                </label>
                <input
                  type="number"
                  min={64}
                  max={16384}
                  value={minSegmentKb}
                  onChange={(e) =>
                    setMinSegmentKb(Number(e.target.value) || 512)
                  }
                  className="w-full rounded-xl border border-white/[0.10] bg-[#09090C] px-3.5 py-2.5 text-zinc-100 outline-none focus:border-white/45"
                />
              </div>

              <div>
                <label className="mb-1.5 block font-medium text-zinc-300">
                  Disk Write Buffer per Connection (KB)
                </label>
                <input
                  type="number"
                  min={64}
                  max={4096}
                  value={diskBufferKb}
                  onChange={(e) =>
                    setDiskBufferKb(Number(e.target.value) || 512)
                  }
                  className="w-full rounded-xl border border-white/[0.10] bg-[#09090C] px-3.5 py-2.5 text-zinc-100 outline-none focus:border-white/45"
                />
              </div>

              <div>
                <label className="mb-1.5 block font-medium text-zinc-300">
                  If File Already Exists
                </label>
                <select
                  value={conflictPolicy}
                  onChange={(e) =>
                    setConflictPolicy(e.target.value as ConflictPolicy)
                  }
                  className="w-full rounded-xl border border-white/[0.10] bg-[#09090C] px-3.5 py-2.5 text-zinc-100 outline-none focus:border-white/45"
                >
                  <option value="rename">Keep both (auto-rename)</option>
                  <option value="overwrite">Replace existing file</option>
                  <option value="skip">Skip download</option>
                  <option value="fail">Ask / stop on duplicate</option>
                </select>
              </div>

              <div>
                <label className="mb-1.5 block font-medium text-zinc-300">
                  Automatic Retry Attempts
                </label>
                <input
                  type="number"
                  min={0}
                  max={20}
                  value={maxRetries}
                  onChange={(e) => setMaxRetries(Number(e.target.value) || 0)}
                  className="w-full rounded-xl border border-white/[0.10] bg-[#09090C] px-3.5 py-2.5 text-zinc-100 outline-none focus:border-white/45"
                />
              </div>
            </div>

            <div
              onClick={() => setAutoResumeOnStartup(!autoResumeOnStartup)}
              className="flex cursor-pointer items-center justify-between rounded-xl border border-white/[0.06] bg-[#09090C] px-4 py-3 text-zinc-200 transition hover:border-white/[0.12]"
            >
              <span>Automatically resume unfinished downloads on launch</span>
              <ToggleSwitch
                checked={autoResumeOnStartup}
                onChange={setAutoResumeOnStartup}
                ariaLabel="Automatically resume unfinished downloads on launch"
              />
            </div>

            <div className="flex justify-end pt-1">
              <button
                type="submit"
                disabled={saving}
                className="inline-flex items-center gap-2 rounded-full bg-white px-5 py-2 font-semibold text-[#09090B] transition hover:bg-zinc-200 disabled:opacity-60"
              >
                <Save className="h-3.5 w-3.5" />
                {saving ? "Saving…" : "Save Changes"}
              </button>
            </div>
          </form>
        )}

        {tab === "downloads" && (
          <ConnectionSpeedPanel
            settings={settings}
            onSave={onSave}
            onStatus={(m) => setStatusMsg(m)}
            onError={(m) => setErrorMsg(m)}
          />
        )}

        {tab === "files" && (
          <FilesExtrasPanel
            settings={settings}
            onSave={onSave}
            onStatus={(m) => setStatusMsg(m)}
            onError={(m) => setErrorMsg(m)}
          />
        )}

        {tab === "file_handling" && (
          <FileHandlingPanel
            settings={settings}
            onSave={onSave}
            onStatus={(m) => setStatusMsg(m)}
            onError={(m) => setErrorMsg(m)}
          />
        )}

        {tab === "instagram" && (
          <InstagramSettingsPanel
            settings={settings}
            onSave={onSave}
            onStatus={(m) => setStatusMsg(m)}
            onError={(m) => setErrorMsg(m)}
          />
        )}

        {tab === "proxy" && (
          <ProxyNetworkPanel
            settings={settings}
            onSave={onSave}
            onStatus={(m) => setStatusMsg(m)}
            onError={(m) => setErrorMsg(m)}
          />
        )}

        {tab === "automation" && (
          <AutomationPanel
            settings={settings}
            onSave={onSave}
            onStatus={(m) => setStatusMsg(m)}
            onError={(m) => setErrorMsg(m)}
          />
        )}

        {tab === "torrents" && (
          <TorrentsSettingsPanel
            settings={settings}
            onSave={onSave}
            onStatus={(m) => setStatusMsg(m)}
            onError={(m) => setErrorMsg(m)}
          />
        )}

        {tab === "notifications" && (
          <NotificationsPanel
            settings={settings}
            onSave={onSave}
            onStatus={(m) => setStatusMsg(m)}
            onError={(m) => setErrorMsg(m)}
            soundEnabled={soundEnabled}
            onToggleSound={onToggleSound}
          />
        )}

        {tab === "browsers" && (
          <div className="space-y-4 rounded-2xl border border-white/[0.08] bg-[#111115] p-5">
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div>
                <h2 className="text-sm font-semibold text-white">
                  Browser Integration
                </h2>
                <p className="mt-0.5 text-zinc-400">
                  Connect Chrome, Brave, Edge, Opera GX, and Firefox for 1-click downloads and floating video capture.
                </p>
              </div>

              <div className="flex items-center gap-2">
                <span
                  className={`inline-flex items-center gap-1.5 rounded-full border px-3 py-1 text-[11px] font-medium ${
                    browserReport?.hostPingOk
                      ? "border-emerald-400/30 bg-emerald-500/10 text-emerald-300"
                      : "border-amber-400/30 bg-amber-500/10 text-amber-300"
                  }`}
                >
                  <CheckCircle2 className="h-3.5 w-3.5" />
                  {browserReport?.hostPingOk ? "Desktop Bridge Active" : "Setup Needed"}
                </span>

                <button
                  type="button"
                  onClick={() => void refreshBrowserAndTools()}
                  title="Refresh browser status"
                  className="rounded-lg border border-white/[0.10] bg-[#09090C] p-2 text-zinc-300 transition hover:text-white"
                >
                  <RefreshCw className="h-3.5 w-3.5" />
                </button>

                <button
                  type="button"
                  disabled={browserBusy}
                  onClick={() => void handleRepairBrowsers()}
                  className="inline-flex items-center gap-1.5 rounded-full bg-white px-4 py-2 font-semibold text-[#09090B] transition hover:bg-zinc-200 disabled:opacity-60"
                >
                  <ShieldCheck className="h-3.5 w-3.5" />
                  {browserBusy ? "Connecting…" : "Connect All Browsers"}
                </button>
              </div>
            </div>

            {browserReport?.competingExtensionDetected && (
              <div className="flex items-start gap-2.5 rounded-xl border border-amber-400/30 bg-amber-400/10 px-3.5 py-2.5 text-[11px] text-amber-200">
                <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0 text-amber-300" />
                <div>
                  <p className="font-semibold text-amber-100">
                    Another download extension is active in your browser
                  </p>
                  <p className="mt-0.5 text-amber-200/90">
                    Disable other download manager extensions in your browser so downloads open directly in Avatarana.
                  </p>
                </div>
              </div>
            )}

            {/* Clean Commercial Browser Cards */}
            <div className="divide-y divide-white/[0.06] rounded-xl border border-white/[0.08] bg-[#09090C]">
              {(browserReport?.browsers ?? []).map((b) => (
                <div
                  key={b.id}
                  className="flex flex-col gap-2.5 px-4 py-3.5 sm:flex-row sm:items-center sm:justify-between"
                >
                  <div className="min-w-0">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="text-[13px] font-semibold text-white">
                        {b.name}
                      </span>
                      <span
                        className={`rounded-full border px-2 py-0.5 text-[10px] ${
                          b.installed
                            ? "border-white/15 bg-white/[0.06] text-zinc-200"
                            : "border-white/[0.06] text-zinc-500"
                        }`}
                      >
                        {b.installed ? "Detected" : "Not installed"}
                      </span>
                      <span
                        className={`rounded-full border px-2 py-0.5 text-[10px] ${
                          b.nativeHostRegistered
                            ? "border-emerald-400/30 bg-emerald-500/10 text-emerald-300"
                            : "border-amber-400/30 bg-amber-500/10 text-amber-300"
                        }`}
                      >
                        {b.nativeHostRegistered ? "Ready" : "Not connected"}
                      </span>
                    </div>
                    <p className="mt-1 text-[11px] text-zinc-400">{b.approvalNote}</p>
                  </div>

                  <button
                    type="button"
                    onClick={() => void handleOpenExtensionFolder(b.id)}
                    className="inline-flex shrink-0 items-center gap-1.5 rounded-full border border-white/[0.12] bg-[#15151B] px-3.5 py-1.5 text-[11px] font-medium text-zinc-200 transition hover:border-white/35 hover:text-white"
                  >
                    <FolderOpen className="h-3.5 w-3.5" />
                    Extension Folder
                  </button>
                </div>
              ))}
            </div>

            {/* Optional Custom Extension ID Disclosure */}
            <div className="pt-1">
              <button
                type="button"
                onClick={() => setShowCustomExtId((v) => !v)}
                className="inline-flex items-center gap-1 text-[11px] font-medium text-zinc-400 transition hover:text-zinc-200"
              >
                {showCustomExtId ? (
                  <ChevronDown className="h-3.5 w-3.5" />
                ) : (
                  <ChevronRight className="h-3.5 w-3.5" />
                )}
                Custom Extension ID
              </button>

              {showCustomExtId && (
                <form
                  onSubmit={(e) => void handleRepairBrowsers(e)}
                  className="mt-2.5 flex flex-wrap gap-2"
                >
                  <input
                    type="text"
                    value={extId}
                    onChange={(e) => setExtId(e.target.value)}
                    placeholder="32-character browser extension ID"
                    className="min-w-[260px] flex-1 rounded-xl border border-white/[0.10] bg-[#09090C] px-3 py-2 font-mono text-[11px] text-zinc-100 outline-none focus:border-white/45"
                  />
                  <button
                    type="submit"
                    disabled={browserBusy}
                    className="rounded-full border border-white/20 bg-white/[0.08] px-4 py-2 text-[11px] font-medium text-white hover:bg-white/[0.14]"
                  >
                    Apply ID
                  </button>
                </form>
              )}
            </div>

            <div className="flex flex-wrap items-center justify-between gap-2 border-t border-white/[0.06] pt-3">
              <span className="text-[11px] text-zinc-500">
                You can pause capture on any website directly from the Avatarana toolbar icon in your browser.
              </span>
              {!confirmUnregister ? (
                <button
                  type="button"
                  onClick={() => setConfirmUnregister(true)}
                  className="inline-flex shrink-0 items-center gap-1.5 rounded-full border border-white/[0.10] bg-[#16161C] px-3 py-1.5 text-[11px] text-zinc-400 transition hover:border-rose-400/40 hover:text-rose-300"
                >
                  <Trash2 className="h-3 w-3" />
                  Disconnect Browsers
                </button>
              ) : (
                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    disabled={browserBusy}
                    onClick={() => void handleUnregisterBrowsers()}
                    className="rounded-full bg-rose-500 px-3 py-1.5 text-[11px] font-semibold text-white hover:bg-rose-400"
                  >
                    Confirm Disconnect
                  </button>
                  <button
                    type="button"
                    onClick={() => setConfirmUnregister(false)}
                    className="rounded-full border border-white/15 px-3 py-1.5 text-[11px] text-zinc-300"
                  >
                    Cancel
                  </button>
                </div>
              )}
            </div>
          </div>
        )}

        {tab === "browsers" && (
          <BrowserInterceptionPanel
            settings={settings}
            onSave={onSave}
            onStatus={(m) => setStatusMsg(m)}
            onError={(m) => setErrorMsg(m)}
          />
        )}

        {tab === "media" && (
          <div className="space-y-4 rounded-2xl border border-white/[0.08] bg-[#111115] p-5">
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div>
                <h2 className="text-sm font-semibold text-white">Media Capture</h2>
                <p className="mt-0.5 text-zinc-400">
                  High-definition video and audio capture from supported websites and streams.
                </p>
              </div>
              <button
                type="button"
                disabled={installingTools}
                onClick={() => void handleInstallTools()}
                className="inline-flex items-center gap-1.5 rounded-full bg-white px-4 py-2 font-semibold text-[#09090B] transition hover:bg-zinc-200 disabled:opacity-60"
              >
                <DownloadIcon className="h-3.5 w-3.5" />
                {installingTools
                  ? "Setting up…"
                  : toolsStatus?.ytdlpAvailable && toolsStatus?.ffmpegAvailable
                  ? "Verify Media Engine"
                  : "Enable HD Media Engine"}
              </button>
            </div>

            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
              <div className="flex items-center justify-between rounded-xl border border-white/[0.08] bg-[#09090C] px-4 py-3.5">
                <div>
                  <div className="font-semibold text-white">Stream Format Extractor</div>
                  <div className="mt-0.5 text-[11px] text-zinc-500">
                    Detects 4K / 1080p / audio-only stream qualities
                  </div>
                </div>
                <span
                  className={`rounded-full border px-2.5 py-0.5 text-[10.5px] font-medium ${
                    toolsStatus?.ytdlpAvailable
                      ? "border-emerald-400/30 bg-emerald-500/10 text-emerald-300"
                      : "border-amber-400/30 bg-amber-500/10 text-amber-300"
                  }`}
                >
                  {toolsStatus?.ytdlpAvailable ? "Ready" : "Not Installed"}
                </span>
              </div>

              <div className="flex items-center justify-between rounded-xl border border-white/[0.08] bg-[#09090C] px-4 py-3.5">
                <div>
                  <div className="font-semibold text-white">HD Video &amp; Audio Merger</div>
                  <div className="mt-0.5 text-[11px] text-zinc-500">
                    Combines separate video and audio tracks losslessly
                  </div>
                </div>
                <span
                  className={`rounded-full border px-2.5 py-0.5 text-[10.5px] font-medium ${
                    toolsStatus?.ffmpegAvailable
                      ? "border-emerald-400/30 bg-emerald-500/10 text-emerald-300"
                      : "border-amber-400/30 bg-amber-500/10 text-amber-300"
                  }`}
                >
                  {toolsStatus?.ffmpegAvailable ? "Ready" : "Not Installed"}
                </span>
              </div>
            </div>

            <div className="rounded-xl border border-white/[0.06] bg-[#09090C] p-4 text-[11px] text-zinc-400">
              When video or audio plays in a connected browser, Avatarana shows a non-intrusive Download button in the upper-right corner without blocking video controls. No media grabber history is stored.
            </div>
          </div>
        )}

        {tab === "scheduler" && (
          <form
            onSubmit={handleSaveSettings}
            className="space-y-4 rounded-2xl border border-white/[0.08] bg-[#111115] p-5"
          >
            <div>
              <h2 className="text-sm font-semibold text-white">
                Scheduler &amp; Queues
              </h2>
              <p className="mt-0.5 text-zinc-400">
                Bandwidth speed limiter and scheduled download queues.
              </p>
            </div>

            <div>
              <label className="mb-1.5 block font-medium text-zinc-300">
                Global Speed Limit (KB/s — set 0 for unlimited)
              </label>
              <input
                type="number"
                min={0}
                value={maxSpeedKbps}
                onChange={(e) => setMaxSpeedKbps(Number(e.target.value) || 0)}
                className="w-full max-w-xs rounded-xl border border-white/[0.10] bg-[#09090C] px-3.5 py-2.5 text-zinc-100 outline-none focus:border-white/45"
              />
            </div>

            <div className="flex items-center justify-between rounded-xl border border-white/[0.06] bg-[#09090C] px-4 py-3.5">
              <div>
                <div className="font-medium text-zinc-200">
                  Scheduled Queues ({queues.length})
                </div>
                <div className="text-[11px] text-zinc-500">
                  Configure overnight transfer windows and queue concurrency.
                </div>
              </div>
              <button
                type="button"
                onClick={onOpenQueues}
                className="rounded-full border border-white/15 bg-white/[0.06] px-4 py-1.5 font-medium text-white transition hover:bg-white/[0.12]"
              >
                Open Queues
              </button>
            </div>

            <div className="flex justify-end">
              <button
                type="submit"
                disabled={saving}
                className="inline-flex items-center gap-2 rounded-full bg-white px-5 py-2 font-semibold text-[#09090B] transition hover:bg-zinc-200 disabled:opacity-60"
              >
                <Save className="h-3.5 w-3.5" />
                {saving ? "Saving…" : "Save Speed Limit"}
              </button>
            </div>
          </form>
        )}

        {tab === "scheduler" && (
          <NightModePanel
            settings={settings}
            onSave={onSave}
            onStatus={(m) => setStatusMsg(m)}
            onError={(m) => setErrorMsg(m)}
          />
        )}

        {tab === "advanced" && (
          <div className="space-y-4">
            <MaintenancePanel
              settings={settings}
              onSave={onSave}
              onStatus={(m) => setStatusMsg(m)}
              onError={(m) => setErrorMsg(m)}
            />
            <IntegrationsView
              tokens={tokens}
              plugins={plugins}
              onCreateToken={onCreateToken}
              onRevokeToken={onRevokeToken}
              onInstallPlugin={onInstallPlugin}
              onTogglePlugin={onTogglePlugin}
              onRemovePlugin={onRemovePlugin}
            />

            <div className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-white/[0.08] bg-[#111115] p-5">
              <div>
                <div className="text-sm font-semibold text-white">
                  Backup &amp; Reset
                </div>
                <p className="text-[11px] text-zinc-400">
                  Copy your download list backup or restore default preferences without deleting files.
                </p>
              </div>
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  onClick={() => void onExportJson()}
                  className="rounded-full border border-white/15 bg-[#16161C] px-3.5 py-1.5 font-medium text-zinc-200 transition hover:border-white/35 hover:text-white"
                >
                  Export Download List
                </button>
                {!confirmReset ? (
                  <button
                    type="button"
                    onClick={() => setConfirmReset(true)}
                    className="inline-flex items-center gap-1.5 rounded-full border border-rose-400/30 bg-rose-500/10 px-3.5 py-1.5 font-medium text-rose-300 transition hover:bg-rose-500/20"
                  >
                    <RotateCcw className="h-3.5 w-3.5" />
                    Reset Defaults
                  </button>
                ) : (
                  <div className="flex items-center gap-1.5">
                    <button
                      type="button"
                      disabled={saving}
                      onClick={() => void handleResetDefaults()}
                      className="rounded-full bg-rose-500 px-3.5 py-1.5 font-semibold text-white hover:bg-rose-400"
                    >
                      Confirm Reset
                    </button>
                    <button
                      type="button"
                      onClick={() => setConfirmReset(false)}
                      className="rounded-full border border-white/15 px-3 py-1.5 text-zinc-300"
                    >
                      Cancel
                    </button>
                  </div>
                )}
              </div>
            </div>
          </div>
        )}

        {tab === "about" && (
          <div className="space-y-4 rounded-2xl border border-white/[0.08] bg-[#111115] p-5">
            <div className="flex items-center justify-between">
              <div>
                <h2 className="text-base font-semibold text-white">Avatarana</h2>
                <p className="text-zinc-400">
                  Version 0.1.0 · High-Speed Download &amp; Media Manager
                </p>
              </div>
              <span className="rounded-full border border-white/15 bg-white/[0.06] px-3 py-1 font-mono text-[11px] text-white">
                MIT / Apache-2.0
              </span>
            </div>

            <div className="rounded-xl border border-white/[0.06] bg-[#09090C] p-4 space-y-2 text-[11.5px] leading-relaxed text-zinc-300">
              <p>
                Avatarana accelerates file transfers with multi-connection segmentation, automatic resume, browser download capture across Chrome, Brave, Edge, Opera GX, and Firefox, and instant lightweight progress windows.
              </p>
              <p className="text-zinc-400">
                Open-source software distributed under the MIT and Apache 2.0 licenses. Optional third-party media binaries are installed separately only upon your request.
              </p>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
