import { useState } from "react";
import { Copy, KeyRound, Puzzle, Trash2 } from "lucide-react";
import type {
  ApiScope,
  ApiTokenRecord,
  CreatedApiToken,
  PluginCapability,
  PluginRecord,
} from "../types";

export function IntegrationsView({
  tokens,
  plugins,
  onCreateToken,
  onRevokeToken,
  onInstallPlugin,
  onTogglePlugin,
  onRemovePlugin,
}: {
  tokens: ApiTokenRecord[];
  plugins: PluginRecord[];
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
  const [tokenName, setTokenName] = useState("");
  const [createdToken, setCreatedToken] = useState<string | null>(null);
  const [pluginName, setPluginName] = useState("");
  const [wasmPath, setWasmPath] = useState("");
  const [error, setError] = useState<string | null>(null);

  const handleTokenCreate = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    try {
      const created = await onCreateToken(tokenName.trim(), [
        "read_downloads",
        "manage_downloads",
        "manage_queues",
        "read_events",
      ]);
      setCreatedToken(created.plaintextToken);
      setTokenName("");
    } catch (err: unknown) {
      setError(String(err));
    }
  };

  const handlePluginInstall = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    try {
      await onInstallPlugin(
        pluginName.trim(),
        "0.1.0",
        "Extension module",
        wasmPath.trim(),
        ["handle_lifecycle_events"]
      );
      setPluginName("");
      setWasmPath("");
    } catch (err: unknown) {
      setError(
        typeof err === "object" && err && "message" in err
          ? String((err as { message: unknown }).message)
          : String(err)
      );
    }
  };

  return (
    <div className="space-y-4 text-xs">
      {error && (
        <div className="rounded-xl border border-rose-500/30 bg-rose-500/10 px-4 py-2.5 text-rose-200">
          {error}
        </div>
      )}

      {/* Remote Control API Keys */}
      <div className="space-y-3 rounded-2xl border border-white/[0.08] bg-[#111115] p-5">
        <div>
          <div className="flex items-center gap-2 text-sm font-semibold text-white">
            <KeyRound className="h-4 w-4 text-white" />
            Remote Control Access Keys
          </div>
          <p className="mt-0.5 text-zinc-400">
            Generate access tokens for CLI automation or remote download clients.
          </p>
        </div>

        <form onSubmit={handleTokenCreate} className="flex flex-wrap gap-2">
          <input
            type="text"
            required
            placeholder="Key label (e.g. Command Line)"
            value={tokenName}
            onChange={(e) => setTokenName(e.target.value)}
            className="min-w-[200px] flex-1 rounded-xl border border-white/[0.10] bg-[#09090C] px-3.5 py-2 text-zinc-100 outline-none transition focus:border-white/45"
          />
          <button
            type="submit"
            className="rounded-full bg-white px-4 py-2 font-semibold text-[#09090B] transition hover:bg-zinc-200"
          >
            Create Key
          </button>
        </form>

        {createdToken && (
          <div className="flex items-center justify-between gap-3 rounded-xl border border-white/25 bg-white/[0.07] px-3.5 py-2.5 font-mono text-[11px] text-white">
            <span className="truncate">Copy key now: {createdToken}</span>
            <button
              type="button"
              onClick={() => void navigator.clipboard.writeText(createdToken)}
              className="shrink-0 text-zinc-300 hover:text-white"
              title="Copy key"
            >
              <Copy className="h-3.5 w-3.5" />
            </button>
          </div>
        )}

        {tokens.length > 0 && (
          <div className="divide-y divide-white/[0.05]">
            {tokens.map((t) => (
              <div key={t.id} className="flex items-center justify-between py-2.5">
                <span className="font-medium text-zinc-200">{t.name}</span>
                <div className="flex items-center gap-2">
                  {t.revoked ? (
                    <span className="text-zinc-500">Revoked</span>
                  ) : (
                    <button
                      type="button"
                      onClick={() => void onRevokeToken(t.id)}
                      className="rounded-full border border-white/[0.12] px-3 py-1 text-zinc-300 transition hover:border-rose-500/40 hover:text-rose-300"
                    >
                      Revoke
                    </button>
                  )}
                </div>
              </div>
            ))}
          </div>
        )}
      </div>

      {/* Plugins */}
      <div className="space-y-3 rounded-2xl border border-white/[0.08] bg-[#111115] p-5">
        <div>
          <div className="flex items-center gap-2 text-sm font-semibold text-white">
            <Puzzle className="h-4 w-4 text-white" />
            Plugins
          </div>
          <p className="mt-0.5 text-zinc-400">
            Extend Avatarana with sandboxed `.wasm` workflow modules.
          </p>
        </div>

        <form
          onSubmit={handlePluginInstall}
          className="grid grid-cols-1 gap-2 sm:grid-cols-3"
        >
          <input
            type="text"
            required
            placeholder="Plugin name"
            value={pluginName}
            onChange={(e) => setPluginName(e.target.value)}
            className="rounded-xl border border-white/[0.10] bg-[#09090C] px-3.5 py-2 text-zinc-100 outline-none transition focus:border-white/45"
          />
          <input
            type="text"
            required
            placeholder="Path to .wasm file"
            value={wasmPath}
            onChange={(e) => setWasmPath(e.target.value)}
            className="rounded-xl border border-white/[0.10] bg-[#09090C] px-3.5 py-2 text-zinc-100 outline-none transition focus:border-white/45"
          />
          <button
            type="submit"
            className="rounded-full bg-white px-4 py-2 font-semibold text-[#09090B] transition hover:bg-zinc-200"
          >
            Add Plugin
          </button>
        </form>

        {plugins.length > 0 && (
          <div className="divide-y divide-white/[0.05]">
            {plugins.map((p) => (
              <div key={p.id} className="flex items-center justify-between py-2.5">
                <div className="font-medium text-zinc-200">
                  {p.name}{" "}
                  <span className="text-[11px] text-zinc-500">v{p.version}</span>
                </div>
                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    onClick={() => void onTogglePlugin(p.id, !p.enabled)}
                    className={`rounded-full px-3 py-1 text-[11px] font-medium transition ${
                      p.enabled
                        ? "bg-white text-[#09090B]"
                        : "border border-white/[0.12] bg-white/[0.05] text-zinc-300"
                    }`}
                  >
                    {p.enabled ? "Enabled" : "Disabled"}
                  </button>
                  <button
                    type="button"
                    onClick={() => void onRemovePlugin(p.id)}
                    className="rounded p-1 text-zinc-500 transition hover:text-rose-400"
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                  </button>
                </div>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}
