import { useState } from "react";
import {
  Bell,
  Clock,
  Database,
  FileCog,
  FolderOpen,
  Gauge,
  Globe,
  Instagram,
  KeyRound,
  Magnet,
  Network,
  RotateCcw,
  Save,
  ShieldCheck,
  Sparkles,
  Trash2,
} from "lucide-react";
import { api } from "../lib/tauri";
import type { AppSettings, FileHandlerRule, UpdateSettingsRequest } from "../types";

interface ToggleRowProps {
  title: string;
  desc?: string;
  checked: boolean;
  onChange: (next: boolean) => void;
}

export function ToggleSwitch({
  checked,
  onChange,
  ariaLabel,
}: {
  checked: boolean;
  onChange: (next: boolean) => void;
  ariaLabel?: string;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={ariaLabel}
      onClick={(e) => {
        e.preventDefault();
        e.stopPropagation();
        onChange(!checked);
      }}
      className={`relative inline-flex h-5 w-9 shrink-0 cursor-pointer items-center rounded-full border transition-colors duration-150 ${
        checked
          ? "border-white bg-white"
          : "border-white/20 bg-zinc-800 hover:border-white/35"
      }`}
    >
      <span
        className={`pointer-events-none inline-block h-3.5 w-3.5 rounded-full transition-transform duration-150 ${
          checked
            ? "translate-x-[18px] bg-[#09090B]"
            : "translate-x-[3px] bg-zinc-400"
        }`}
      />
    </button>
  );
}

export function SettingToggleRow({ title, desc, checked, onChange }: ToggleRowProps) {
  return (
    <div
      role="button"
      tabIndex={0}
      onClick={() => onChange(!checked)}
      onKeyDown={(e) => {
        if (e.key === " " || e.key === "Enter") {
          e.preventDefault();
          onChange(!checked);
        }
      }}
      className="flex cursor-pointer items-center justify-between gap-4 rounded-xl border border-white/[0.06] bg-[#09090C] px-4 py-3 text-zinc-200 transition hover:border-white/[0.12]"
    >
      <div>
        <div className="font-medium text-zinc-100">{title}</div>
        {desc && <div className="text-[11px] text-zinc-500">{desc}</div>}
      </div>
      <ToggleSwitch checked={checked} onChange={onChange} ariaLabel={title} />
    </div>
  );
}

interface ExtraPanelProps {
  settings: AppSettings;
  onSave: (patch: UpdateSettingsRequest) => Promise<void>;
  onStatus: (msg: string) => void;
  onError: (msg: string) => void;
}

export function GeneralExtraToggles({
  settings,
  onSave,
  onStatus,
  onError,
}: ExtraPanelProps) {
  const toggle = (patch: UpdateSettingsRequest, label: string) => {
    void onSave(patch)
      .then(() => onStatus(`${label} updated.`))
      .catch((e) => onError(e instanceof Error ? e.message : String(e)));
  };

  return (
    <div className="space-y-2.5 pt-1">
      <SettingToggleRow
        title="Start minimized"
        desc="Launch directly into the background without showing the main window"
        checked={settings.startMinimized ?? false}
        onChange={(v) => toggle({ startMinimized: v }, "Start minimized")}
      />
      <SettingToggleRow
        title="Close to system tray"
        desc="Keep downloads running when closing the main window"
        checked={settings.closeToTray ?? true}
        onChange={(v) => toggle({ closeToTray: v }, "Close to tray")}
      />
      <SettingToggleRow
        title="Remember window position"
        desc="Restore previous window size and position on launch"
        checked={settings.rememberWindowPosition ?? true}
        onChange={(v) =>
          toggle({ rememberWindowPosition: v }, "Remember window position")
        }
      />
      <SettingToggleRow
        title="Confirm before exiting when downloads are active"
        checked={settings.confirmExitWhenActive ?? true}
        onChange={(v) =>
          toggle({ confirmExitWhenActive: v }, "Exit confirmation")
        }
      />
      <SettingToggleRow
        title="Portable mode preference"
        desc="Store configuration flag for portable installations"
        checked={settings.portableMode ?? false}
        onChange={(v) => toggle({ portableMode: v }, "Portable mode")}
      />
      <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-white/[0.06] bg-[#09090C] px-4 py-3">
        <div>
          <div className="font-medium text-zinc-100">Accent Theme</div>
          <div className="text-[11px] text-zinc-500">
            Customize highlight accent (defaults to Obsidian White)
          </div>
        </div>
        <select
          value={settings.themeAccent ?? "white"}
          onChange={(e) =>
            toggle({ themeAccent: e.target.value }, "Accent theme")
          }
          className="av-input h-9 px-3 text-xs"
        >
          <option value="white">Obsidian White</option>
          <option value="emerald">Emerald</option>
          <option value="sky">Sky Blue</option>
          <option value="amber">Amber</option>
        </select>
      </div>
      <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-white/[0.06] bg-[#09090C] px-4 py-3">
        <div>
          <div className="font-medium text-zinc-100">Language</div>
          <div className="text-[11px] text-zinc-500">
            Preferred display language for Avatarana
          </div>
        </div>
        <select
          value={settings.language ?? "en"}
          onChange={(e) => toggle({ language: e.target.value }, "Language")}
          className="av-input h-9 px-3 text-xs"
        >
          <option value="en">English</option>
          <option value="hi">हिन्दी (Hindi)</option>
          <option value="es">Español</option>
          <option value="fr">Français</option>
          <option value="de">Deutsch</option>
          <option value="ja">日本語</option>
          <option value="zh">中文</option>
        </select>
      </div>
    </div>
  );
}

export function ConnectionSpeedPanel({
  settings,
  onSave,
  onStatus,
  onError,
}: ExtraPanelProps) {
  const [snailEnabled, setSnailEnabled] = useState(
    settings.snailModeEnabled ?? false
  );
  const [snailKbps, setSnailKbps] = useState(
    Math.round((settings.snailModeSpeedBps ?? 512 * 1024) / 1024)
  );
  const [retryInterval, setRetryInterval] = useState(
    settings.retryIntervalSecs ?? 5
  );
  const [connectTimeout, setConnectTimeout] = useState(
    settings.connectTimeoutSecs ?? 20
  );
  const [readTimeout, setReadTimeout] = useState(
    settings.readTimeoutSecs ?? 60
  );
  const [perServer, setPerServer] = useState(
    settings.perServerMaxConnections ?? 16
  );
  const [userAgent, setUserAgent] = useState(settings.customUserAgent ?? "");
  const [preferIpv4, setPreferIpv4] = useState(settings.preferIpv4 ?? false);
  const [saving, setSaving] = useState(false);

  const save = async (e: React.FormEvent) => {
    e.preventDefault();
    setSaving(true);
    try {
      await onSave({
        snailModeEnabled: snailEnabled,
        snailModeSpeedBps: Math.max(64, snailKbps) * 1024,
        retryIntervalSecs: Math.max(1, Math.min(300, retryInterval)),
        connectTimeoutSecs: Math.max(3, Math.min(120, connectTimeout)),
        readTimeoutSecs: Math.max(5, Math.min(600, readTimeout)),
        perServerMaxConnections: Math.max(1, Math.min(32, perServer)),
        customUserAgent: userAgent.trim(),
        preferIpv4,
      });
      onStatus("Connection & speed settings saved.");
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err));
    } finally {
      setSaving(false);
    }
  };

  return (
    <form onSubmit={save} className="av-card space-y-4 p-5">
      <div className="flex items-center gap-3">
        <span className="av-icon-box h-9 w-9">
          <Gauge className="h-4 w-4" />
        </span>
        <div>
          <h3 className="text-sm font-semibold text-white">
            Snail Mode, Timeouts &amp; Network Policy
          </h3>
          <p className="text-[11px] text-zinc-500">
            Fine-tune retry intervals, socket timeouts, per-server limits, and custom User-Agent.
          </p>
        </div>
      </div>

      <SettingToggleRow
        title="Snail Mode"
        desc="Temporarily cap download speed so browsing and calls stay smooth"
        checked={snailEnabled}
        onChange={setSnailEnabled}
      />

      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3">
        <label className="space-y-1 text-zinc-300">
          <span>Snail Mode Cap (KB/s)</span>
          <input
            type="number"
            min={64}
            value={snailKbps}
            onChange={(e) => setSnailKbps(Number(e.target.value) || 64)}
            className="av-input h-9 w-full px-3"
          />
        </label>
        <label className="space-y-1 text-zinc-300">
          <span>Retry Interval (sec)</span>
          <input
            type="number"
            min={1}
            max={300}
            value={retryInterval}
            onChange={(e) => setRetryInterval(Number(e.target.value) || 5)}
            className="av-input h-9 w-full px-3"
          />
        </label>
        <label className="space-y-1 text-zinc-300">
          <span>Per-Server Max Connections</span>
          <input
            type="number"
            min={1}
            max={32}
            value={perServer}
            onChange={(e) => setPerServer(Number(e.target.value) || 16)}
            className="av-input h-9 w-full px-3"
          />
        </label>
        <label className="space-y-1 text-zinc-300">
          <span>Connect Timeout (sec)</span>
          <input
            type="number"
            min={3}
            max={120}
            value={connectTimeout}
            onChange={(e) => setConnectTimeout(Number(e.target.value) || 20)}
            className="av-input h-9 w-full px-3"
          />
        </label>
        <label className="space-y-1 text-zinc-300">
          <span>Read Timeout (sec)</span>
          <input
            type="number"
            min={5}
            max={600}
            value={readTimeout}
            onChange={(e) => setReadTimeout(Number(e.target.value) || 60)}
            className="av-input h-9 w-full px-3"
          />
        </label>
      </div>

      <label className="block space-y-1 text-zinc-300">
        <span>Custom User-Agent (optional)</span>
        <input
          type="text"
          placeholder="Leave blank for Avatarana default"
          value={userAgent}
          onChange={(e) => setUserAgent(e.target.value)}
          className="av-input h-9 w-full px-3"
        />
      </label>

      <SettingToggleRow
        title="Prefer IPv4"
        desc="Saved preference for connections where OS routing allows"
        checked={preferIpv4}
        onChange={setPreferIpv4}
      />

      <p className="text-[11px] text-zinc-500">
        Note: HTTP/1.1 multi-socket pooling is active by default (HTTP/2 &amp; HTTP/3 multiplexing crates are not bundled in offline builds).
      </p>

      <div className="flex justify-end">
        <button type="submit" disabled={saving} className="av-btn-primary h-9 px-4 text-xs">
          <Save className="h-3.5 w-3.5" />
          {saving ? "Saving…" : "Save Network Tuning"}
        </button>
      </div>
    </form>
  );
}

export function FilesExtrasPanel({
  settings,
  onSave,
  onStatus,
  onError,
}: ExtraPanelProps) {
  const [tempDir, setTempDir] = useState(settings.tempDownloadDir ?? "");
  const [naming, setNaming] = useState(settings.customNamingTemplate ?? "");
  const [diskWarnMb, setDiskWarnMb] = useState(
    settings.diskSpaceWarningMb ?? 1024
  );
  const [prealloc, setPrealloc] = useState(settings.preallocateFiles ?? true);
  const [preserveTs, setPreserveTs] = useState(
    settings.preserveServerTimestamps ?? false
  );
  const [cleanupInc, setCleanupInc] = useState(
    settings.autoCleanupIncomplete ?? false
  );
  const [autoOrg, setAutoOrg] = useState(
    settings.autoOrganizeByCategory ?? true
  );
  const [saving, setSaving] = useState(false);

  const save = async (e: React.FormEvent) => {
    e.preventDefault();
    setSaving(true);
    try {
      await onSave({
        tempDownloadDir: tempDir.trim(),
        customNamingTemplate: naming.trim(),
        diskSpaceWarningMb: Math.max(0, diskWarnMb),
        preallocateFiles: prealloc,
        preserveServerTimestamps: preserveTs,
        autoCleanupIncomplete: cleanupInc,
        autoOrganizeByCategory: autoOrg,
      });
      onStatus("File & folder policies saved.");
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err));
    } finally {
      setSaving(false);
    }
  };

  return (
    <form onSubmit={save} className="av-card space-y-4 p-5">
      <h3 className="text-sm font-semibold text-white">
        Temporary Directory &amp; File Handling
      </h3>

      <div>
        <label className="mb-1 block text-zinc-300">
          Temporary Download Directory (optional)
        </label>
        <div className="flex gap-2">
          <input
            type="text"
            placeholder="Uses destination folder by default"
            value={tempDir}
            onChange={(e) => setTempDir(e.target.value)}
            className="av-input h-9 flex-1 px-3"
          />
          <button
            type="button"
            onClick={() => {
              void api
                .pickFolder(tempDir)
                .then((p) => {
                  if (p) setTempDir(p);
                })
                .catch((e) => onError(String(e)));
            }}
            className="av-btn-secondary h-9 px-3 text-xs"
          >
            <FolderOpen className="h-3.5 w-3.5" />
            Browse
          </button>
        </div>
      </div>

      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
        <label className="space-y-1 text-zinc-300">
          <span>Custom Naming Template (optional)</span>
          <input
            type="text"
            placeholder="{name}.{ext}"
            value={naming}
            onChange={(e) => setNaming(e.target.value)}
            className="av-input h-9 w-full px-3 font-mono text-[11px]"
          />
        </label>
        <label className="space-y-1 text-zinc-300">
          <span>Low Disk-Space Warning Threshold (MB)</span>
          <input
            type="number"
            min={0}
            value={diskWarnMb}
            onChange={(e) => setDiskWarnMb(Number(e.target.value) || 0)}
            className="av-input h-9 w-full px-3"
          />
        </label>
      </div>

      <div className="space-y-2">
        <SettingToggleRow
          title="Pre-allocate disk space for segmented downloads"
          checked={prealloc}
          onChange={setPrealloc}
        />
        <SettingToggleRow
          title="Preserve server timestamps (Last-Modified)"
          checked={preserveTs}
          onChange={setPreserveTs}
        />
        <SettingToggleRow
          title="Auto-clean abandoned incomplete .part files"
          checked={cleanupInc}
          onChange={setCleanupInc}
        />
        <SettingToggleRow
          title="Auto-organize completed downloads by category"
          checked={autoOrg}
          onChange={setAutoOrg}
        />
      </div>

      <div className="flex justify-end">
        <button type="submit" disabled={saving} className="av-btn-primary h-9 px-4 text-xs">
          <Save className="h-3.5 w-3.5" />
          {saving ? "Saving…" : "Save File Rules"}
        </button>
      </div>
    </form>
  );
}

export function ProxyNetworkPanel({
  settings,
  onSave,
  onStatus,
  onError,
}: ExtraPanelProps) {
  const [proxyMode, setProxyMode] = useState(settings.proxyMode ?? "system");
  const [proxyUrl, setProxyUrl] = useState(settings.proxyUrl ?? "");
  const [iface, setIface] = useState(settings.networkInterface ?? "");
  const [dns, setDns] = useState(settings.dnsServer ?? "");
  const [saving, setSaving] = useState(false);

  const save = async (e: React.FormEvent) => {
    e.preventDefault();
    setSaving(true);
    try {
      await onSave({
        proxyMode,
        proxyUrl: proxyUrl.trim(),
        networkInterface: iface.trim(),
        dnsServer: dns.trim(),
      });
      onStatus("Proxy & network preferences saved.");
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err));
    } finally {
      setSaving(false);
    }
  };

  return (
    <form onSubmit={save} className="av-card space-y-4 p-5">
      <div className="flex items-center gap-3">
        <span className="av-icon-box h-9 w-9">
          <Network className="h-4 w-4" />
        </span>
        <div>
          <h2 className="text-sm font-semibold text-white">Proxy &amp; Network</h2>
          <p className="text-[11px] text-zinc-500">
            Configure proxy mode, optional server address, interface, and DNS preference.
          </p>
        </div>
      </div>

      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
        <label className="space-y-1 text-zinc-300">
          <span>Proxy Mode</span>
          <select
            value={proxyMode}
            onChange={(e) => setProxyMode(e.target.value)}
            className="av-input h-9 w-full px-3"
          >
            <option value="system">System Proxy</option>
            <option value="none">No Proxy (Direct)</option>
            <option value="http">HTTP Proxy</option>
            <option value="https">HTTPS Proxy</option>
            <option value="socks5">SOCKS5 Proxy</option>
          </select>
        </label>
        <label className="space-y-1 text-zinc-300">
          <span>Proxy URL</span>
          <input
            type="text"
            placeholder="http://127.0.0.1:8080"
            value={proxyUrl}
            onChange={(e) => setProxyUrl(e.target.value)}
            className="av-input h-9 w-full px-3 font-mono text-[11px]"
          />
        </label>
        <label className="space-y-1 text-zinc-300">
          <span>Network / VPN Interface (optional)</span>
          <input
            type="text"
            placeholder="Auto"
            value={iface}
            onChange={(e) => setIface(e.target.value)}
            className="av-input h-9 w-full px-3"
          />
        </label>
        <label className="space-y-1 text-zinc-300">
          <span>DNS Server Preference (optional)</span>
          <input
            type="text"
            placeholder="System default (e.g. 1.1.1.1)"
            value={dns}
            onChange={(e) => setDns(e.target.value)}
            className="av-input h-9 w-full px-3 font-mono text-[11px]"
          />
        </label>
      </div>

      <p className="text-[11px] text-zinc-500">
        Credentials and proxy tokens are never printed in logs or UI diagnostics. SOCKS5 transport requires enabling the optional `reqwest/socks` build feature.
      </p>

      <div className="flex justify-end">
        <button type="submit" disabled={saving} className="av-btn-primary h-9 px-4 text-xs">
          <Save className="h-3.5 w-3.5" />
          {saving ? "Saving…" : "Save Network Settings"}
        </button>
      </div>
    </form>
  );
}

export function AuthHostersPanel() {
  return (
    <div className="av-card space-y-4 p-5">
      <div className="flex items-center gap-3">
        <span className="av-icon-box h-9 w-9">
          <KeyRound className="h-4 w-4" />
        </span>
        <div>
          <h2 className="text-sm font-semibold text-white">
            Authentication &amp; File Hosters
          </h2>
          <p className="text-[11px] text-zinc-500">
            Authorized account tokens and privacy safeguards.
          </p>
        </div>
      </div>

      <div className="space-y-2.5 text-xs text-zinc-300">
        <div className="rounded-xl border border-white/[0.06] bg-[#09090C] p-3.5">
          <div className="font-semibold text-white">Security &amp; Privacy Guarantee</div>
          <p className="mt-1 text-[11px] text-zinc-400">
            Avatarana never scrapes browser cookies, never stores plaintext passwords in logs, and strictly refuses DRM, paywall, or unauthorized access bypasses.
          </p>
        </div>
        <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-3">
          {["Real-Debrid", "AllDebrid", "Premiumize"].map((provider) => (
            <div
              key={provider}
              className="rounded-xl border border-white/[0.07] bg-[#09090C] p-3.5"
            >
              <div className="font-medium text-white">{provider}</div>
              <div className="mt-1 text-[11px] text-zinc-500">
                Not connected · Requires official API adapter &amp; OS keychain vault
              </div>
            </div>
          ))}
        </div>
        <p className="text-[11px] text-zinc-500">
          For private/gated Hugging Face repositories, pass your token directly in the **Tools → Hugging Face** view. API bearer tokens for Avatarana&apos;s local remote server are managed under **Advanced &amp; Backup**.
        </p>
      </div>
    </div>
  );
}

export function AutomationPanel({
  settings,
  onSave,
  onStatus,
  onError,
}: ExtraPanelProps) {
  const [postAction, setPostAction] = useState(
    settings.postQueueAction ?? "none"
  );
  const [autoExtract, setAutoExtract] = useState(
    settings.autoExtractArchives ?? false
  );
  const [deleteAfter, setDeleteAfter] = useState(
    settings.deleteArchiveAfterExtract ?? false
  );
  const [autoVerify, setAutoVerify] = useState(
    settings.autoVerifyChecksum ?? true
  );
  const [script, setScript] = useState(settings.postDownloadScript ?? "");
  const [avCmd, setAvCmd] = useState(settings.antivirusCommand ?? "");
  const [saving, setSaving] = useState(false);

  const save = async (e: React.FormEvent) => {
    e.preventDefault();
    setSaving(true);
    try {
      await onSave({
        postQueueAction: postAction,
        autoExtractArchives: autoExtract,
        deleteArchiveAfterExtract: deleteAfter,
        autoVerifyChecksum: autoVerify,
        postDownloadScript: script.trim(),
        antivirusCommand: avCmd.trim(),
      });
      onStatus("Automation settings saved.");
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err));
    } finally {
      setSaving(false);
    }
  };

  return (
    <form onSubmit={save} className="av-card space-y-4 p-5">
      <div className="flex items-center gap-3">
        <span className="av-icon-box h-9 w-9">
          <Sparkles className="h-4 w-4" />
        </span>
        <div>
          <h2 className="text-sm font-semibold text-white">Automation</h2>
          <p className="text-[11px] text-zinc-500">
            Post-queue power actions, archive handling, checksum verification, and hooks.
          </p>
        </div>
      </div>

      <label className="block space-y-1 text-zinc-300">
        <span>After Queue Completion</span>
        <select
          value={postAction}
          onChange={(e) => setPostAction(e.target.value)}
          className="av-input h-9 w-full max-w-xs px-3"
        >
          <option value="none">Do Nothing</option>
          <option value="notify">Show Notification</option>
          <option value="sleep">Sleep Computer</option>
          <option value="shutdown">Shut Down Computer</option>
        </select>
      </label>

      <div className="space-y-2">
        <SettingToggleRow
          title="Automatically verify checksum (SHA-256) when provided"
          checked={autoVerify}
          onChange={setAutoVerify}
        />
        <SettingToggleRow
          title="Auto-extract supported archives (ZIP / 7z / RAR via system tool)"
          checked={autoExtract}
          onChange={setAutoExtract}
        />
        <SettingToggleRow
          title="Delete archive after successful extraction"
          checked={deleteAfter}
          onChange={setDeleteAfter}
        />
      </div>

      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
        <label className="space-y-1 text-zinc-300">
          <span>Post-Download Script Path (optional)</span>
          <input
            type="text"
            placeholder="e.g. C:\\scripts\\on-complete.ps1"
            value={script}
            onChange={(e) => setScript(e.target.value)}
            className="av-input h-9 w-full px-3 font-mono text-[11px]"
          />
        </label>
        <label className="space-y-1 text-zinc-300">
          <span>Antivirus Scanner Command (optional)</span>
          <input
            type="text"
            placeholder="e.g. MpCmdRun.exe -Scan -ScanType 3"
            value={avCmd}
            onChange={(e) => setAvCmd(e.target.value)}
            className="av-input h-9 w-full px-3 font-mono text-[11px]"
          />
        </label>
      </div>

      <div className="flex justify-end">
        <button type="submit" disabled={saving} className="av-btn-primary h-9 px-4 text-xs">
          <Save className="h-3.5 w-3.5" />
          {saving ? "Saving…" : "Save Automation"}
        </button>
      </div>
    </form>
  );
}

export function TorrentsSettingsPanel({
  settings,
  onSave,
  onStatus,
  onError,
}: ExtraPanelProps) {
  const [uploadKbps, setUploadKbps] = useState(
    Math.round((settings.torrentUploadLimitBps ?? 0) / 1024)
  );
  const [ratio, setRatio] = useState(settings.torrentSeedRatioLimit ?? 0);
  const [seedMins, setSeedMins] = useState(settings.torrentSeedTimeMins ?? 0);
  const [maxPeers, setMaxPeers] = useState(settings.torrentMaxPeers ?? 50);
  const [seqDefault, setSeqDefault] = useState(
    settings.torrentSequentialDefault ?? false
  );
  const [saving, setSaving] = useState(false);

  const save = async (e: React.FormEvent) => {
    e.preventDefault();
    setSaving(true);
    try {
      await onSave({
        torrentUploadLimitBps: Math.max(0, uploadKbps) * 1024,
        torrentSeedRatioLimit: Math.max(0, ratio),
        torrentSeedTimeMins: Math.max(0, seedMins),
        torrentMaxPeers: Math.max(1, Math.min(500, maxPeers)),
        torrentSequentialDefault: seqDefault,
      });
      onStatus("Torrent preferences saved.");
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err));
    } finally {
      setSaving(false);
    }
  };

  return (
    <form onSubmit={save} className="av-card space-y-4 p-5">
      <div className="flex items-center gap-3">
        <span className="av-icon-box h-9 w-9">
          <Magnet className="h-4 w-4" />
        </span>
        <div>
          <h2 className="text-sm font-semibold text-white">Torrents</h2>
          <p className="text-[11px] text-zinc-500">
            Configure BitTorrent peer limits, seeding rules, and sequential defaults.
          </p>
        </div>
      </div>

      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-4">
        <label className="space-y-1 text-zinc-300">
          <span>Upload Limit (KB/s, 0=unlimited)</span>
          <input
            type="number"
            min={0}
            value={uploadKbps}
            onChange={(e) => setUploadKbps(Number(e.target.value) || 0)}
            className="av-input h-9 w-full px-3"
          />
        </label>
        <label className="space-y-1 text-zinc-300">
          <span>Max Peers</span>
          <input
            type="number"
            min={1}
            max={500}
            value={maxPeers}
            onChange={(e) => setMaxPeers(Number(e.target.value) || 50)}
            className="av-input h-9 w-full px-3"
          />
        </label>
        <label className="space-y-1 text-zinc-300">
          <span>Seed Ratio Limit</span>
          <input
            type="number"
            step="0.1"
            min={0}
            value={ratio}
            onChange={(e) => setRatio(Number(e.target.value) || 0)}
            className="av-input h-9 w-full px-3"
          />
        </label>
        <label className="space-y-1 text-zinc-300">
          <span>Seed Time Limit (min)</span>
          <input
            type="number"
            min={0}
            value={seedMins}
            onChange={(e) => setSeedMins(Number(e.target.value) || 0)}
            className="av-input h-9 w-full px-3"
          />
        </label>
      </div>

      <SettingToggleRow
        title="Download pieces sequentially by default"
        desc="Useful for previewing media files as they download"
        checked={seqDefault}
        onChange={setSeqDefault}
      />

      <p className="text-[11px] text-zinc-500">
        Avatarana&apos;s built-in tracker &amp; peer-wire engine supports magnet links and `.torrent` files. DHT, PEX, LPD, UPnP, and NAT-PMP are not yet implemented in `avatarana-torrent`.
      </p>

      <div className="flex justify-end">
        <button type="submit" disabled={saving} className="av-btn-primary h-9 px-4 text-xs">
          <Save className="h-3.5 w-3.5" />
          {saving ? "Saving…" : "Save Torrent Settings"}
        </button>
      </div>
    </form>
  );
}

export function NotificationsPanel({
  settings,
  onSave,
  onStatus,
  onError,
  soundEnabled,
  onToggleSound,
}: ExtraPanelProps & {
  soundEnabled: boolean;
  onToggleSound: (next: boolean) => void;
}) {
  const toggle = (patch: UpdateSettingsRequest, label: string) => {
    void onSave(patch)
      .then(() => onStatus(`${label} updated.`))
      .catch((e) => onError(e instanceof Error ? e.message : String(e)));
  };

  return (
    <div className="av-card space-y-4 p-5">
      <div className="flex items-center gap-3">
        <span className="av-icon-box h-9 w-9">
          <Bell className="h-4 w-4" />
        </span>
        <div>
          <h2 className="text-sm font-semibold text-white">Notifications</h2>
          <p className="text-[11px] text-zinc-500">
            Choose which download alerts and audio chimes are enabled.
          </p>
        </div>
      </div>

      <div className="space-y-2">
        <SettingToggleRow
          title="Play sound when a download finishes"
          checked={soundEnabled}
          onChange={onToggleSound}
        />
        <SettingToggleRow
          title="Silent mode (suppress non-critical alerts)"
          checked={settings.silentMode ?? false}
          onChange={(v) => toggle({ silentMode: v }, "Silent mode")}
        />
        <SettingToggleRow
          title="Notify when a download starts"
          checked={settings.notifyOnStart ?? false}
          onChange={(v) => toggle({ notifyOnStart: v }, "Start notification")}
        />
        <SettingToggleRow
          title="Notify when a download completes"
          checked={settings.notifyOnComplete ?? true}
          onChange={(v) =>
            toggle({ notifyOnComplete: v }, "Completion notification")
          }
        />
        <SettingToggleRow
          title="Notify when a download fails"
          checked={settings.notifyOnFailure ?? true}
          onChange={(v) =>
            toggle({ notifyOnFailure: v }, "Failure notification")
          }
        />
        <SettingToggleRow
          title="Notify when a queue completes"
          checked={settings.notifyOnQueueComplete ?? true}
          onChange={(v) =>
            toggle({ notifyOnQueueComplete: v }, "Queue notification")
          }
        />
        <SettingToggleRow
          title="Warn when a download link expires"
          checked={settings.notifyOnUrlExpiry ?? true}
          onChange={(v) =>
            toggle({ notifyOnUrlExpiry: v }, "URL expiration warning")
          }
        />
        <SettingToggleRow
          title="Warn on low disk space"
          checked={settings.notifyOnDiskLow ?? true}
          onChange={(v) =>
            toggle({ notifyOnDiskLow: v }, "Disk-space warning")
          }
        />
      </div>
    </div>
  );
}

export function MaintenancePanel({
  settings,
  onSave,
  onStatus,
  onError,
}: ExtraPanelProps) {
  const [cleanupDays, setCleanupDays] = useState(
    settings.autoCleanupHistoryDays ?? 0
  );
  const [logLevel, setLogLevel] = useState(settings.logLevel ?? "info");
  const [busy, setBusy] = useState(false);

  return (
    <div className="av-card space-y-4 p-5">
      <div className="flex items-center gap-3">
        <span className="av-icon-box h-9 w-9">
          <Database className="h-4 w-4" />
        </span>
        <div>
          <h2 className="text-sm font-semibold text-white">
            Backup, Database Maintenance &amp; Logs
          </h2>
          <p className="text-[11px] text-zinc-500">
            Verify SQLite integrity, reclaim unused space, export/import settings, and open logs.
          </p>
        </div>
      </div>

      <div className="flex flex-wrap gap-2">
        <button
          type="button"
          disabled={busy}
          onClick={async () => {
            setBusy(true);
            try {
              const res = await api.checkDbIntegrity();
              onStatus(`SQLite integrity check: ${res}`);
            } catch (err) {
              onError(err instanceof Error ? err.message : String(err));
            } finally {
              setBusy(false);
            }
          }}
          className="av-btn-secondary h-9 px-3.5 text-xs"
        >
          <ShieldCheck className="h-3.5 w-3.5" />
          Check DB Integrity
        </button>
        <button
          type="button"
          disabled={busy}
          onClick={async () => {
            setBusy(true);
            try {
              await api.vacuumDb();
              onStatus("Database optimized (VACUUM completed).");
            } catch (err) {
              onError(err instanceof Error ? err.message : String(err));
            } finally {
              setBusy(false);
            }
          }}
          className="av-btn-secondary h-9 px-3.5 text-xs"
        >
          <Database className="h-3.5 w-3.5" />
          Optimize Database
        </button>
        <button
          type="button"
          onClick={async () => {
            try {
              const json = await api.exportSettingsJson();
              await navigator.clipboard.writeText(json);
              onStatus("Copied settings backup JSON to clipboard.");
            } catch (err) {
              onError(err instanceof Error ? err.message : String(err));
            }
          }}
          className="av-btn-secondary h-9 px-3.5 text-xs"
        >
          Export Settings JSON
        </button>
        <button
          type="button"
          onClick={async () => {
            try {
              const raw = await navigator.clipboard.readText();
              await api.importSettingsJson(raw);
              onStatus("Imported settings from clipboard JSON.");
            } catch (err) {
              onError(err instanceof Error ? err.message : String(err));
            }
          }}
          className="av-btn-secondary h-9 px-3.5 text-xs"
        >
          Import Settings from Clipboard
        </button>
        <button
          type="button"
          onClick={() => {
            void api
              .openLogsFolder()
              .catch((e) => onError(e instanceof Error ? e.message : String(e)));
          }}
          className="av-btn-secondary h-9 px-3.5 text-xs"
        >
          <FolderOpen className="h-3.5 w-3.5" />
          Open Logs Folder
        </button>
      </div>

      <div className="grid grid-cols-1 gap-3 border-t border-white/[0.06] pt-3 sm:grid-cols-2">
        <div className="flex items-end gap-2">
          <label className="flex-1 space-y-1 text-zinc-300">
            <span>Auto-cleanup History Older Than (days, 0=off)</span>
            <input
              type="number"
              min={0}
              value={cleanupDays}
              onChange={(e) => setCleanupDays(Number(e.target.value) || 0)}
              className="av-input h-9 w-full px-3"
            />
          </label>
          <button
            type="button"
            disabled={busy || cleanupDays <= 0}
            onClick={async () => {
              setBusy(true);
              try {
                const count = await api.cleanupOldHistory(cleanupDays);
                onStatus(`Cleaned up ${count} old download record(s).`);
              } catch (err) {
                onError(err instanceof Error ? err.message : String(err));
              } finally {
                setBusy(false);
              }
            }}
            className="av-btn-secondary h-9 px-3 text-xs"
          >
            <Trash2 className="h-3.5 w-3.5" />
            Clean Now
          </button>
        </div>

        <label className="space-y-1 text-zinc-300">
          <span>Log Level</span>
          <select
            value={logLevel}
            onChange={(e) => {
              const next = e.target.value;
              setLogLevel(next);
              void onSave({ logLevel: next }).then(() =>
                onStatus(`Log level set to ${next}.`)
              );
            }}
            className="av-input h-9 w-full px-3"
          >
            <option value="error">Error</option>
            <option value="warn">Warn</option>
            <option value="info">Info (Default)</option>
            <option value="debug">Debug</option>
          </select>
        </label>
      </div>
    </div>
  );
}

export function BrowserInterceptionPanel({
  settings,
  onSave,
  onStatus,
  onError,
}: ExtraPanelProps) {
  const [bridgeEnabled, setBridgeEnabled] = useState(
    settings.browserBridgeEnabled ?? true
  );
  const [autoIntercept, setAutoIntercept] = useState(
    settings.autoInterceptDownloads ?? true
  );
  const [extensions, setExtensions] = useState(
    settings.interceptExtensions ??
      "zip,7z,rar,tar,gz,exe,msi,dmg,pkg,deb,AppImage,iso,pdf,doc,docx,xls,xlsx,ppt,pptx,mp4,mkv,webm,mov,mp3,flac,m4a,wav,apk"
  );
  const [minSizeKb, setMinSizeKb] = useState(settings.interceptMinSizeKb ?? 0);
  const [allowlist, setAllowlist] = useState(settings.domainAllowlist ?? "");
  const [blocklist, setBlocklist] = useState(settings.domainBlocklist ?? "");
  const [modifierBypass, setModifierBypass] = useState(
    settings.modifierKeyBypass ?? true
  );
  const [nativeFallback, setNativeFallback] = useState(
    settings.browserNativeFallback ?? true
  );
  const [saving, setSaving] = useState(false);

  const handleSave = async (e: React.FormEvent) => {
    e.preventDefault();
    setSaving(true);
    try {
      await onSave({
        browserBridgeEnabled: bridgeEnabled,
        autoInterceptDownloads: autoIntercept,
        interceptExtensions: extensions.trim(),
        interceptMinSizeKb: Math.max(0, minSizeKb),
        domainAllowlist: allowlist.trim(),
        domainBlocklist: blocklist.trim(),
        modifierKeyBypass: modifierBypass,
        browserNativeFallback: nativeFallback,
      });
      onStatus("Browser interception rules saved.");
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err));
    } finally {
      setSaving(false);
    }
  };

  return (
    <form
      onSubmit={handleSave}
      className="space-y-4 rounded-2xl border border-white/[0.08] bg-[#111115] p-5"
    >
      <div className="flex items-center gap-2.5">
        <span className="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg border border-white/10 bg-[#09090C] text-white">
          <Globe className="h-3.5 w-3.5" />
        </span>
        <div>
          <h3 className="text-sm font-semibold text-white">
            Interception Rules
          </h3>
          <p className="text-[11px] text-zinc-400">
            Control which browser downloads Avatarana captures automatically.
          </p>
        </div>
      </div>

      <div className="space-y-2.5">
        <SettingToggleRow
          title="Enable extension bridge"
          desc="Allow connected browser extensions to communicate with Avatarana"
          checked={bridgeEnabled}
          onChange={setBridgeEnabled}
        />
        <SettingToggleRow
          title="Automatic file interception"
          desc="Intercept matching file downloads initiated in connected browsers"
          checked={autoIntercept}
          onChange={setAutoIntercept}
        />
        <SettingToggleRow
          title="Modifier-key bypass"
          desc="Hold Alt/Option while clicking a link to keep the download inside the browser"
          checked={modifierBypass}
          onChange={setModifierBypass}
        />
        <SettingToggleRow
          title="Native browser download fallback"
          desc="Let the browser handle a download if Avatarana is closed or rejects the URL"
          checked={nativeFallback}
          onChange={setNativeFallback}
        />
      </div>

      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
        <label className="space-y-1 text-zinc-300 sm:col-span-2">
          <span>Captured File Extensions (comma-separated)</span>
          <input
            type="text"
            value={extensions}
            onChange={(e) => setExtensions(e.target.value)}
            className="av-input h-9 w-full px-3 font-mono text-[11px]"
          />
        </label>

        <label className="space-y-1 text-zinc-300">
          <span>Minimum File Size Threshold (KB, 0 = all sizes)</span>
          <input
            type="number"
            min={0}
            value={minSizeKb}
            onChange={(e) => setMinSizeKb(Number(e.target.value) || 0)}
            className="av-input h-9 w-full px-3"
          />
        </label>

        <div className="hidden sm:block" />

        <label className="space-y-1 text-zinc-300">
          <span>Domain Allowlist (comma-separated, optional)</span>
          <input
            type="text"
            value={allowlist}
            onChange={(e) => setAllowlist(e.target.value)}
            placeholder="e.g. github.com, huggingface.co"
            className="av-input h-9 w-full px-3"
          />
        </label>

        <label className="space-y-1 text-zinc-300">
          <span>Domain Blocklist (comma-separated, optional)</span>
          <input
            type="text"
            value={blocklist}
            onChange={(e) => setBlocklist(e.target.value)}
            placeholder="e.g. intranet.local, example.org"
            className="av-input h-9 w-full px-3"
          />
        </label>
      </div>

      <div className="flex justify-end">
        <button
          type="submit"
          disabled={saving}
          className="av-btn-primary h-9 px-4 text-xs"
        >
          <Save className="h-3.5 w-3.5" />
          {saving ? "Saving…" : "Save Interception Rules"}
        </button>
      </div>
    </form>
  );
}

const WEEK_DAYS = [
  { id: "mon", label: "Mon" },
  { id: "tue", label: "Tue" },
  { id: "wed", label: "Wed" },
  { id: "thu", label: "Thu" },
  { id: "fri", label: "Fri" },
  { id: "sat", label: "Sat" },
  { id: "sun", label: "Sun" },
];

export function NightModePanel({
  settings,
  onSave,
  onStatus,
  onError,
}: ExtraPanelProps) {
  const [enabled, setEnabled] = useState(settings.nightModeEnabled ?? false);
  const [start, setStart] = useState(settings.nightModeStart || "01:00");
  const [stop, setStop] = useState(settings.nightModeStop || "07:00");
  const [speedKbps, setSpeedKbps] = useState(
    Math.round((settings.nightModeSpeedBps ?? 0) / 1024)
  );
  const [days, setDays] = useState<string[]>(
    settings.nightModeDays?.length
      ? settings.nightModeDays
      : WEEK_DAYS.map((d) => d.id)
  );
  const [autoResume, setAutoResume] = useState(
    settings.autoResumeScheduledQueues ?? true
  );
  const [saving, setSaving] = useState(false);

  const toggleDay = (dayId: string) => {
    setDays((prev) =>
      prev.includes(dayId) ? prev.filter((d) => d !== dayId) : [...prev, dayId]
    );
  };

  const handleSave = async (e: React.FormEvent) => {
    e.preventDefault();
    setSaving(true);
    try {
      await onSave({
        nightModeEnabled: enabled,
        nightModeStart: start,
        nightModeStop: stop,
        nightModeSpeedBps: Math.max(0, speedKbps) * 1024,
        nightModeDays: days,
        autoResumeScheduledQueues: autoResume,
      });
      onStatus("Night mode & schedule preferences saved.");
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err));
    } finally {
      setSaving(false);
    }
  };

  return (
    <form
      onSubmit={handleSave}
      className="space-y-4 rounded-2xl border border-white/[0.08] bg-[#111115] p-5"
    >
      <div className="flex items-center gap-2.5">
        <span className="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg border border-white/10 bg-[#09090C] text-white">
          <Clock className="h-3.5 w-3.5" />
        </span>
        <div>
          <h3 className="text-sm font-semibold text-white">
            Night Download Mode &amp; Schedule
          </h3>
          <p className="text-[11px] text-zinc-400">
            Configure overnight download windows, active days, and scheduled speed caps.
          </p>
        </div>
      </div>

      <div className="space-y-2.5">
        <SettingToggleRow
          title="Enable Night Download Mode"
          desc="Apply the scheduled window and speed limit on selected days"
          checked={enabled}
          onChange={setEnabled}
        />
        <SettingToggleRow
          title="Automatically resume scheduled queues"
          desc="Resume eligible queues when the scheduled window begins"
          checked={autoResume}
          onChange={setAutoResume}
        />
      </div>

      <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
        <label className="space-y-1 text-zinc-300">
          <span>Start Time</span>
          <input
            type="time"
            value={start}
            onChange={(e) => setStart(e.target.value)}
            className="av-input h-9 w-full px-3"
          />
        </label>
        <label className="space-y-1 text-zinc-300">
          <span>Stop Time</span>
          <input
            type="time"
            value={stop}
            onChange={(e) => setStop(e.target.value)}
            className="av-input h-9 w-full px-3"
          />
        </label>
        <label className="space-y-1 text-zinc-300">
          <span>Night Speed Limit (KB/s, 0 = unlimited)</span>
          <input
            type="number"
            min={0}
            value={speedKbps}
            onChange={(e) => setSpeedKbps(Number(e.target.value) || 0)}
            className="av-input h-9 w-full px-3"
          />
        </label>
      </div>

      <div className="space-y-1.5">
        <span className="block text-zinc-300">Active Days</span>
        <div className="flex flex-wrap gap-1.5">
          {WEEK_DAYS.map((day) => {
            const active = days.includes(day.id);
            return (
              <button
                key={day.id}
                type="button"
                onClick={() => toggleDay(day.id)}
                className={`h-8 rounded-full border px-3 text-[11px] font-medium transition ${
                  active
                    ? "border-white bg-white text-[#09090B]"
                    : "border-white/[0.12] bg-[#09090C] text-zinc-400 hover:border-white/30 hover:text-zinc-200"
                }`}
              >
                {day.label}
              </button>
            );
          })}
        </div>
      </div>

      <div className="flex justify-end">
        <button
          type="submit"
          disabled={saving}
          className="av-btn-primary h-9 px-4 text-xs"
        >
          <Save className="h-3.5 w-3.5" />
          {saving ? "Saving…" : "Save Schedule"}
        </button>
      </div>
    </form>
  );
}

const DEFAULT_FILE_HANDLERS: FileHandlerRule[] = [
  {
    category: "video",
    label: "Video",
    extensions: "mp4,mkv,avi,mov,webm",
    appPath: "",
    afterAction: "none",
  },
  {
    category: "audio",
    label: "Audio",
    extensions: "mp3,wav,flac,aac,m4a",
    appPath: "",
    afterAction: "none",
  },
  {
    category: "documents",
    label: "Documents",
    extensions: "pdf,doc,docx,txt,xls,xlsx,ppt,pptx",
    appPath: "",
    afterAction: "none",
  },
  {
    category: "images",
    label: "Images",
    extensions: "png,jpg,jpeg,webp,svg",
    appPath: "",
    afterAction: "none",
  },
  {
    category: "archives",
    label: "Archives",
    extensions: "zip,rar,7z,tar,gz",
    appPath: "",
    afterAction: "none",
  },
  {
    category: "software",
    label: "Software",
    extensions: "exe,msi,apk,dmg,deb,appimage",
    appPath: "",
    afterAction: "none",
  },
];

export function FileHandlingPanel({
  settings,
  onSave,
  onStatus,
  onError,
}: ExtraPanelProps) {
  const [rules, setRules] = useState<FileHandlerRule[]>(() =>
    settings.fileHandlers && settings.fileHandlers.length > 0
      ? settings.fileHandlers
      : DEFAULT_FILE_HANDLERS
  );
  const [saving, setSaving] = useState(false);

  const updateRule = (idx: number, patch: Partial<FileHandlerRule>) => {
    setRules((prev) =>
      prev.map((r, i) => (i === idx ? { ...r, ...patch } : r))
    );
  };

  const handleBrowseApp = async (idx: number) => {
    try {
      const picked = await api.pickExecutable(rules[idx]?.appPath || undefined);
      if (picked) {
        updateRule(idx, { appPath: picked });
      }
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err));
    }
  };

  const handleSave = async (e: React.FormEvent) => {
    e.preventDefault();
    setSaving(true);
    try {
      await onSave({ fileHandlers: rules });
      onStatus("File handling & default applications saved.");
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err));
    } finally {
      setSaving(false);
    }
  };

  return (
    <form
      onSubmit={handleSave}
      className="space-y-4 rounded-2xl border border-white/[0.08] bg-[#111115] p-5"
    >
      <div className="flex items-center justify-between gap-3">
        <div className="flex items-center gap-2.5">
          <span className="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg border border-white/10 bg-[#09090C] text-white">
            <FileCog className="h-3.5 w-3.5" />
          </span>
          <div>
            <h2 className="text-sm font-semibold text-white">
              File Handling &amp; Default Applications
            </h2>
            <p className="text-[11px] text-zinc-400">
              Choose which external player, viewer, or editor opens downloaded files by category.
            </p>
          </div>
        </div>
        <button
          type="button"
          onClick={() => setRules(DEFAULT_FILE_HANDLERS)}
          className="av-btn-secondary h-8 px-3 text-[11px]"
        >
          <RotateCcw className="h-3 w-3" />
          Reset All
        </button>
      </div>

      <div className="space-y-3">
        {rules.map((rule, idx) => (
          <div
            key={rule.category}
            className="space-y-2.5 rounded-xl border border-white/[0.07] bg-[#09090C] p-3.5"
          >
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div>
                <span className="text-xs font-semibold text-white">
                  {rule.label}
                </span>
                <span className="ml-2 font-mono text-[10.5px] text-zinc-500">
                  {rule.extensions.toUpperCase()}
                </span>
              </div>
              <select
                value={rule.afterAction}
                onChange={(e) =>
                  updateRule(idx, { afterAction: e.target.value })
                }
                aria-label={`${rule.label} after download action`}
                className="av-input h-8 px-2.5 text-[11px]"
              >
                <option value="none">After download: Do nothing</option>
                <option value="open">After download: Open file</option>
                <option value="open_folder">After download: Open folder</option>
                <option value="open_with">After download: Open with app below</option>
              </select>
            </div>

            <div className="flex flex-wrap items-center gap-2 sm:flex-nowrap">
              <input
                type="text"
                placeholder="System default application"
                value={rule.appPath}
                onChange={(e) => updateRule(idx, { appPath: e.target.value })}
                className="av-input h-9 min-w-[180px] flex-1 px-3 text-[11.5px]"
              />
              <button
                type="button"
                onClick={() => void handleBrowseApp(idx)}
                className="av-btn-secondary h-9 shrink-0 px-3 text-[11px]"
              >
                <FolderOpen className="h-3.5 w-3.5" />
                Browse…
              </button>
              <button
                type="button"
                onClick={() =>
                  updateRule(idx, { appPath: "", afterAction: "none" })
                }
                title="Reset to system default"
                className="av-btn-secondary h-9 shrink-0 px-2.5 text-[11px]"
              >
                <RotateCcw className="h-3.5 w-3.5" />
              </button>
            </div>
          </div>
        ))}
      </div>

      <div className="flex justify-end">
        <button
          type="submit"
          disabled={saving}
          className="av-btn-primary h-9 px-4 text-xs"
        >
          <Save className="h-3.5 w-3.5" />
          {saving ? "Saving…" : "Save File Handling"}
        </button>
      </div>
    </form>
  );
}

export function InstagramSettingsPanel({
  settings,
  onSave,
  onStatus,
  onError,
}: ExtraPanelProps) {
  const [defaultDir, setDefaultDir] = useState(
    settings.instagramDefaultDir ?? ""
  );
  const [quality, setQuality] = useState(
    settings.instagramPreferredQuality || "best"
  );
  const [autoSubfolder, setAutoSubfolder] = useState(
    settings.instagramAutoSubfolder ?? false
  );
  const [saving, setSaving] = useState(false);

  const handleBrowse = async () => {
    try {
      const picked = await api.pickFolder(defaultDir || undefined);
      if (picked) {
        const validated = await api.validateWritableDir(picked);
        setDefaultDir(validated);
        onStatus(`Selected writable folder: ${validated}`);
      }
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err));
    }
  };

  const handleResetDir = async () => {
    try {
      const base = await api.defaultDownloadDir();
      setDefaultDir(base);
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err));
    }
  };

  const handleSave = async (e: React.FormEvent) => {
    e.preventDefault();
    setSaving(true);
    try {
      let validatedDir = defaultDir.trim();
      if (validatedDir) {
        validatedDir = await api.validateWritableDir(validatedDir);
      }
      await onSave({
        instagramDefaultDir: validatedDir,
        instagramPreferredQuality: quality,
        instagramAutoSubfolder: autoSubfolder,
      });
      setDefaultDir(validatedDir);
      onStatus("Instagram downloader preferences saved.");
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err));
    } finally {
      setSaving(false);
    }
  };

  return (
    <form
      onSubmit={handleSave}
      className="space-y-4 rounded-2xl border border-white/[0.08] bg-[#111115] p-5"
    >
      <div className="flex items-center gap-2.5">
        <span className="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg border border-white/10 bg-[#09090C] text-white">
          <Instagram className="h-3.5 w-3.5" />
        </span>
        <div>
          <h2 className="text-sm font-semibold text-white">
            Instagram Downloader
          </h2>
          <p className="text-[11px] text-zinc-400">
            Configure defaults for publicly accessible Reels, videos, images, and carousel posts.
          </p>
        </div>
      </div>

      <div className="space-y-3">
        <label className="block space-y-1.5 text-zinc-300">
          <span>Default Instagram Save Folder (optional)</span>
          <div className="flex flex-wrap gap-2 sm:flex-nowrap">
            <input
              type="text"
              placeholder="Uses Videos / Images category folder by default"
              value={defaultDir}
              onChange={(e) => setDefaultDir(e.target.value)}
              className="av-input h-10 min-w-[200px] flex-1 px-3.5"
            />
            <button
              type="button"
              onClick={() => void handleBrowse()}
              className="av-btn-secondary h-10 shrink-0 px-3.5 text-xs"
            >
              <FolderOpen className="h-3.5 w-3.5" />
              Browse…
            </button>
            <button
              type="button"
              onClick={() => void handleResetDir()}
              title="Reset to default folder"
              className="av-btn-secondary h-10 shrink-0 px-3 text-xs"
            >
              <RotateCcw className="h-3.5 w-3.5" />
            </button>
          </div>
        </label>

        <label className="block space-y-1.5 text-zinc-300">
          <span>Preferred Media Quality</span>
          <select
            value={quality}
            onChange={(e) => setQuality(e.target.value)}
            className="av-input h-10 w-full max-w-xs px-3"
          >
            <option value="best">Best available (Original)</option>
            <option value="1080p">1080p Full HD</option>
            <option value="720p">720p HD</option>
            <option value="audio">Audio only</option>
          </select>
        </label>

        <SettingToggleRow
          title="Save carousel posts into a subfolder"
          desc="Organize multi-item carousel downloads into their own folder"
          checked={autoSubfolder}
          onChange={setAutoSubfolder}
        />
      </div>

      <div className="rounded-xl border border-white/[0.06] bg-[#09090C] p-3.5 text-[11px] text-zinc-400">
        Only publicly accessible Instagram posts, Reels, and carousels are supported. Private accounts, login-gated content, and DRM-protected media are not bypassed.
      </div>

      <div className="flex justify-end">
        <button
          type="submit"
          disabled={saving}
          className="av-btn-primary h-9 px-4 text-xs"
        >
          <Save className="h-3.5 w-3.5" />
          {saving ? "Saving…" : "Save Instagram Preferences"}
        </button>
      </div>
    </form>
  );
}
