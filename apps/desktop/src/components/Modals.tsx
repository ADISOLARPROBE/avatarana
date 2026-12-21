import { useEffect, useState } from "react";
import { ChevronDown, ChevronRight, Download as DownloadIcon, FolderOpen, X } from "lucide-react";
import { formatBytes } from "../lib/format";
import { api } from "../lib/tauri";
import type {
  AddDownloadRequest,
  Category,
  ConflictPolicy,
  CreateCategoryRequest,
  Download,
  IncomingDownloadPrompt,
} from "../types";

export function AddDownloadModal({
  categories,
  defaultSegments,
  defaultConflictPolicy,
  initialPrompt,
  onClose,
  onSubmit,
}: {
  categories: Category[];
  defaultSegments: number;
  defaultConflictPolicy: ConflictPolicy;
  initialPrompt?: IncomingDownloadPrompt | null;
  onClose: () => void;
  onSubmit: (req: AddDownloadRequest) => Promise<void>;
}) {
  const [url, setUrl] = useState(initialPrompt?.url ?? "");
  const [fileName, setFileName] = useState(initialPrompt?.fileName ?? "");
  const [fileNameDirty, setFileNameDirty] = useState(false);
  const [categoryId, setCategoryId] = useState("");
  const [outputDir, setOutputDir] = useState("");
  const [segments, setSegments] = useState(0);
  const [conflictPolicy, setConflictPolicy] =
    useState<ConflictPolicy>(defaultConflictPolicy);
  const [mirrorText, setMirrorText] = useState("");
  const [expectedSha256, setExpectedSha256] = useState("");
  const [startImmediately, setStartImmediately] = useState(true);
  const [showAdvanced, setShowAdvanced] = useState(false);
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [duplicateCount, setDuplicateCount] = useState(0);

  useEffect(() => {
    if (!initialPrompt) return;
    setUrl(initialPrompt.url);
    if (!fileNameDirty && initialPrompt.fileName) {
      setFileName(initialPrompt.fileName);
    }
  }, [initialPrompt, fileNameDirty]);

  useEffect(() => {
    const trimmed = url.trim();
    if (!trimmed.startsWith("http://") && !trimmed.startsWith("https://")) {
      setDuplicateCount(0);
      return;
    }
    const timer = setTimeout(() => {
      void api
        .findDuplicates(trimmed)
        .then((dups) => setDuplicateCount(dups.length))
        .catch(() => setDuplicateCount(0));
    }, 250);
    return () => clearTimeout(timer);
  }, [url]);

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    setSubmitting(true);
    try {
      const mirrorUrls = mirrorText
        .split(/\r?\n/)
        .map((s) => s.trim())
        .filter((s) => s.length > 0);
      await onSubmit({
        url: url.trim(),
        fileName: fileName.trim() || undefined,
        outputDir: outputDir.trim() || undefined,
        categoryId: categoryId || undefined,
        conflictPolicy,
        requestedSegments: segments > 0 ? segments : undefined,
        expectedSha256: expectedSha256.trim() || undefined,
        mirrorUrls: mirrorUrls.length > 0 ? mirrorUrls : undefined,
        customHeaders: initialPrompt?.referrer
          ? [["Referer", initialPrompt.referrer]]
          : undefined,
        startImmediately,
      });
      onClose();
    } catch (err: unknown) {
      const msg =
        typeof err === "object" && err && "message" in err
          ? String((err as { message: unknown }).message)
          : String(err);
      setError(msg);
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 p-4 backdrop-blur-xs">
      <div className="w-full max-w-lg rounded-2xl border border-white/[0.10] bg-[#111115] shadow-2xl">
        <div className="flex items-center justify-between border-b border-white/[0.07] px-5 py-4">
          <div className="flex items-center gap-2">
            <DownloadIcon className="h-4 w-4 text-white" />
            <h2 className="text-sm font-semibold text-white">
              {initialPrompt ? "Download with Avatarana" : "New Download"}
            </h2>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg p-1 text-zinc-400 transition hover:bg-white/[0.07] hover:text-white"
          >
            <X className="h-4 w-4" />
          </button>
        </div>
        <form onSubmit={handleSubmit} className="space-y-4 p-5 text-xs">
          {initialPrompt && (
            <div className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-white/15 bg-white/[0.05] px-3.5 py-2 text-[11px] text-zinc-200">
              <span className="truncate font-medium">
                {(() => {
                  try {
                    return new URL(initialPrompt.url).hostname;
                  } catch {
                    return "Incoming file";
                  }
                })()}
              </span>
              <span className="font-mono text-zinc-400">
                {initialPrompt.fileSize && initialPrompt.fileSize > 0
                  ? formatBytes(initialPrompt.fileSize)
                  : "Auto-detect size"}
              </span>
            </div>
          )}
          {error && (
            <div className="rounded-xl border border-rose-500/30 bg-rose-500/10 px-3.5 py-2.5 text-rose-200">
              {error}
            </div>
          )}
          {duplicateCount > 0 && (
            <div className="rounded-xl border border-amber-500/30 bg-amber-500/10 px-3.5 py-2 text-amber-200">
              This link already exists in your downloads ({duplicateCount}).
            </div>
          )}
          <div>
            <label className="mb-1.5 block font-medium text-zinc-300">
              Download Link
            </label>
            <input
              type="url"
              required
              autoFocus
              placeholder="https://example.com/file.zip"
              value={url}
              onChange={(e) => setUrl(e.target.value)}
              className="w-full rounded-xl border border-white/[0.10] bg-[#09090C] px-3.5 py-2.5 text-zinc-100 outline-none transition focus:border-white/45"
            />
          </div>

          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
            <div>
              <label className="mb-1.5 block font-medium text-zinc-300">
                Save As (optional)
              </label>
              <input
                type="text"
                placeholder="Automatic filename"
                value={fileName}
                onChange={(e) => {
                  setFileNameDirty(true);
                  setFileName(e.target.value);
                }}
                className="w-full rounded-xl border border-white/[0.10] bg-[#09090C] px-3.5 py-2.5 text-zinc-100 outline-none transition focus:border-white/45"
              />
            </div>
            <div>
              <label className="mb-1.5 block font-medium text-zinc-300">
                Folder
              </label>
              <select
                value={categoryId}
                onChange={(e) => setCategoryId(e.target.value)}
                className="w-full rounded-xl border border-white/[0.10] bg-[#09090C] px-3.5 py-2.5 text-zinc-100 outline-none transition focus:border-white/45"
              >
                <option value="">Automatic by file type</option>
                {categories.map((c) => (
                  <option key={c.id} value={c.id}>
                    {c.name}
                  </option>
                ))}
              </select>
            </div>
          </div>

          <button
            type="button"
            onClick={() => setShowAdvanced((v) => !v)}
            className="inline-flex items-center gap-1 text-[11px] font-medium text-zinc-400 transition hover:text-zinc-200"
          >
            {showAdvanced ? (
              <ChevronDown className="h-3.5 w-3.5" />
            ) : (
              <ChevronRight className="h-3.5 w-3.5" />
            )}
            More options
          </button>

          {showAdvanced && (
            <div className="space-y-3 rounded-xl border border-white/[0.06] bg-[#0B0B0E] p-3.5">
              <div className="grid grid-cols-2 gap-3">
                <div>
                  <label className="mb-1 block text-[11px] text-zinc-400">
                    Connections (0 = Auto up to {defaultSegments})
                  </label>
                  <input
                    type="number"
                    min={0}
                    max={32}
                    value={segments}
                    onChange={(e) => setSegments(Math.max(0, Number(e.target.value) || 0))}
                    className="w-full rounded-lg border border-white/[0.10] bg-[#09090C] px-3 py-2 text-zinc-100 outline-none focus:border-white/45"
                  />
                </div>
                <div>
                  <label className="mb-1 block text-[11px] text-zinc-400">
                    If file exists
                  </label>
                  <select
                    value={conflictPolicy}
                    onChange={(e) =>
                      setConflictPolicy(e.target.value as ConflictPolicy)
                    }
                    className="w-full rounded-lg border border-white/[0.10] bg-[#09090C] px-3 py-2 text-zinc-100 outline-none focus:border-white/45"
                  >
                    <option value="rename">Keep both</option>
                    <option value="overwrite">Replace existing</option>
                    <option value="skip">Skip</option>
                    <option value="fail">Stop</option>
                  </select>
                </div>
              </div>

              <div>
                <label className="mb-1 block text-[11px] text-zinc-400">
                  Custom Save Folder (optional)
                </label>
                <div className="flex gap-2">
                  <input
                    type="text"
                    placeholder="Default download directory"
                    value={outputDir}
                    onChange={(e) => setOutputDir(e.target.value)}
                    className="flex-1 rounded-lg border border-white/[0.10] bg-[#09090C] px-3 py-2 text-zinc-100 outline-none focus:border-white/45"
                  />
                  <button
                    type="button"
                    onClick={() => {
                      void api
                        .pickFolder(outputDir || undefined)
                        .then((picked) => {
                          if (picked) {
                            void api
                              .validateWritableDir(picked)
                              .then((validated) => {
                                setOutputDir(validated);
                                setError(null);
                              })
                              .catch((err) =>
                                setError(
                                  typeof err === "object" && err && "message" in err
                                    ? String((err as { message: unknown }).message)
                                    : String(err)
                                )
                              );
                          }
                        })
                        .catch((err) =>
                          setError(
                            typeof err === "object" && err && "message" in err
                              ? String((err as { message: unknown }).message)
                              : String(err)
                          )
                        );
                    }}
                    className="inline-flex shrink-0 items-center gap-1.5 rounded-lg border border-white/[0.12] bg-[#16161C] px-3 py-2 text-[11px] font-medium text-zinc-200 transition hover:border-white/35 hover:text-white"
                  >
                    <FolderOpen className="h-3.5 w-3.5" />
                    Browse…
                  </button>
                </div>
              </div>

              <div>
                <label className="mb-1 block text-[11px] text-zinc-400">
                  Additional Mirror URLs (optional, one per line)
                </label>
                <textarea
                  rows={2}
                  placeholder="https://mirror.example.com/file.zip"
                  value={mirrorText}
                  onChange={(e) => setMirrorText(e.target.value)}
                  className="w-full rounded-lg border border-white/[0.10] bg-[#09090C] px-3 py-2 font-mono text-[11px] text-zinc-100 outline-none focus:border-white/45"
                />
              </div>

              <div>
                <label className="mb-1 block text-[11px] text-zinc-400">
                  SHA-256 Checksum (optional)
                </label>
                <input
                  type="text"
                  placeholder="Verify file integrity against SHA-256 hash"
                  value={expectedSha256}
                  onChange={(e) => setExpectedSha256(e.target.value)}
                  className="w-full rounded-lg border border-white/[0.10] bg-[#09090C] px-3 py-2 font-mono text-[11px] text-zinc-100 outline-none focus:border-white/45"
                />
              </div>

              <label className="flex cursor-pointer items-center gap-2 text-zinc-300">
                <input
                  type="checkbox"
                  checked={startImmediately}
                  onChange={(e) => setStartImmediately(e.target.checked)}
                  className="rounded border-zinc-600 accent-white"
                />
                Start immediately
              </label>
            </div>
          )}

          <div className="flex justify-end gap-2 pt-2">
            <button
              type="button"
              onClick={onClose}
              className="rounded-full border border-white/[0.10] bg-[#18181E] px-4 py-2 font-medium text-zinc-300 transition hover:bg-[#22222A]"
            >
              Cancel
            </button>
            <button
              type="submit"
              disabled={submitting}
              className="rounded-full bg-white px-5 py-2 font-semibold text-[#09090B] transition hover:bg-zinc-200 disabled:opacity-60"
            >
              {submitting ? "Starting…" : "Download Now"}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}

export function NewCategoryModal({
  onClose,
  onSubmit,
}: {
  onClose: () => void;
  onSubmit: (req: CreateCategoryRequest) => Promise<void>;
}) {
  const [name, setName] = useState("");
  const [defaultDir, setDefaultDir] = useState("");
  const [extensions, setExtensions] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    setSubmitting(true);
    try {
      await onSubmit({
        name: name.trim(),
        defaultDir: defaultDir.trim() || undefined,
        extensions: extensions
          .split(",")
          .map((s) => s.trim())
          .filter(Boolean),
      });
      onClose();
    } catch (err: unknown) {
      const msg =
        typeof err === "object" && err && "message" in err
          ? String((err as { message: unknown }).message)
          : String(err);
      setError(msg);
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 p-4 backdrop-blur-xs">
      <div className="w-full max-w-md rounded-2xl border border-white/[0.10] bg-[#111115] shadow-2xl">
        <div className="flex items-center justify-between border-b border-white/[0.07] px-5 py-4">
          <h2 className="text-sm font-semibold text-white">New Folder</h2>
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg p-1 text-zinc-400 transition hover:bg-white/[0.07] hover:text-white"
          >
            <X className="h-4 w-4" />
          </button>
        </div>
        <form onSubmit={handleSubmit} className="space-y-4 p-5 text-xs">
          {error && (
            <div className="rounded-xl border border-rose-500/30 bg-rose-500/10 px-3 py-2 text-rose-200">
              {error}
            </div>
          )}
          <div>
            <label className="mb-1.5 block font-medium text-zinc-300">
              Folder Name
            </label>
            <input
              type="text"
              required
              autoFocus
              placeholder="e.g. Projects"
              value={name}
              onChange={(e) => setName(e.target.value)}
              className="w-full rounded-xl border border-white/[0.10] bg-[#09090C] px-3.5 py-2.5 text-zinc-100 outline-none transition focus:border-white/45"
            />
          </div>
          <div>
            <label className="mb-1.5 block font-medium text-zinc-300">
              File Extensions (optional)
            </label>
            <input
              type="text"
              placeholder="iso, dmg, zip"
              value={extensions}
              onChange={(e) => setExtensions(e.target.value)}
              className="w-full rounded-xl border border-white/[0.10] bg-[#09090C] px-3.5 py-2.5 text-zinc-100 outline-none transition focus:border-white/45"
            />
          </div>
          <div>
            <label className="mb-1.5 block font-medium text-zinc-300">
              Save Path (optional)
            </label>
            <input
              type="text"
              placeholder="Automatic subfolder inside Downloads"
              value={defaultDir}
              onChange={(e) => setDefaultDir(e.target.value)}
              className="w-full rounded-xl border border-white/[0.10] bg-[#09090C] px-3.5 py-2.5 text-zinc-100 outline-none transition focus:border-white/45"
            />
          </div>
          <div className="flex justify-end gap-2 pt-2">
            <button
              type="button"
              onClick={onClose}
              className="rounded-full border border-white/[0.10] bg-[#18181E] px-4 py-2 font-medium text-zinc-300 transition hover:bg-[#22222A]"
            >
              Cancel
            </button>
            <button
              type="submit"
              disabled={submitting}
              className="rounded-full bg-white px-5 py-2 font-semibold text-[#09090B] transition hover:bg-zinc-200 disabled:opacity-60"
            >
              {submitting ? "Creating…" : "Create"}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}

export function RemoveConfirmModal({
  download,
  onClose,
  onConfirm,
}: {
  download: Download;
  onClose: () => void;
  onConfirm: (deleteFile: boolean) => Promise<void>;
}) {
  const [deleteFile, setDeleteFile] = useState(false);
  const [busy, setBusy] = useState(false);

  const handleConfirm = async () => {
    setBusy(true);
    try {
      await onConfirm(deleteFile);
      onClose();
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 p-4 backdrop-blur-xs">
      <div className="w-full max-w-md rounded-2xl border border-white/[0.10] bg-[#111115] p-5 text-xs shadow-2xl">
        <h3 className="text-sm font-semibold text-white">Remove Download</h3>
        <p className="mt-2 text-zinc-400">
          Remove{" "}
          <span className="font-medium text-zinc-200">
            {download.fileName ?? download.sourceUrl}
          </span>{" "}
          from your list?
        </p>

        {download.outputPath && (
          <label className="mt-4 flex cursor-pointer items-center gap-2 rounded-xl border border-white/[0.08] bg-[#09090C] p-3 text-zinc-300">
            <input
              type="checkbox"
              checked={deleteFile}
              onChange={(e) => setDeleteFile(e.target.checked)}
              className="accent-rose-500"
            />
            Also delete saved file from disk
          </label>
        )}

        <div className="mt-5 flex justify-end gap-2">
          <button
            type="button"
            onClick={onClose}
            className="rounded-full border border-white/[0.10] bg-[#18181E] px-4 py-2 font-medium text-zinc-300 transition hover:bg-[#22222A]"
          >
            Cancel
          </button>
          <button
            type="button"
            disabled={busy}
            onClick={handleConfirm}
            className="rounded-full bg-rose-500 px-5 py-2 font-semibold text-white transition hover:bg-rose-400 disabled:opacity-60"
          >
            {busy ? "Removing…" : "Remove"}
          </button>
        </div>
      </div>
    </div>
  );
}

export function ImportUrlsModal({
  onClose,
  onSubmit,
}: {
  onClose: () => void;
  onSubmit: (urls: string[]) => Promise<void>;
}) {
  const [raw, setRaw] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    setBusy(true);
    try {
      const urls = raw
        .split(/\r?\n/)
        .map((s) => s.trim())
        .filter((s) => s.length > 0 && !s.startsWith("#"));
      await onSubmit(urls);
      onClose();
    } catch (err: unknown) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 p-4 backdrop-blur-xs">
      <div className="w-full max-w-lg rounded-2xl border border-white/[0.10] bg-[#111115] shadow-2xl">
        <div className="flex items-center justify-between border-b border-white/[0.07] px-5 py-4">
          <h2 className="text-sm font-semibold text-white">Batch Import Links</h2>
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg p-1 text-zinc-400 transition hover:bg-white/[0.07] hover:text-white"
          >
            <X className="h-4 w-4" />
          </button>
        </div>
        <form onSubmit={handleSubmit} className="space-y-4 p-5 text-xs">
          {error && (
            <div className="rounded-xl border border-rose-500/30 bg-rose-500/10 px-3 py-2 text-rose-200">
              {error}
            </div>
          )}
          <textarea
            rows={7}
            required
            placeholder={"Paste one URL per line:\nhttps://example.com/file1.zip\nhttps://example.com/file2.iso"}
            value={raw}
            onChange={(e) => setRaw(e.target.value)}
            className="w-full rounded-xl border border-white/[0.10] bg-[#09090C] p-3.5 font-mono text-[11px] text-zinc-100 outline-none transition focus:border-white/45"
          />
          <div className="flex justify-end gap-2">
            <button
              type="button"
              onClick={onClose}
              className="rounded-full border border-white/[0.10] bg-[#18181E] px-4 py-2 font-medium text-zinc-300 transition hover:bg-[#22222A]"
            >
              Cancel
            </button>
            <button
              type="submit"
              disabled={busy}
              className="rounded-full bg-white px-5 py-2 font-semibold text-[#09090B] transition hover:bg-zinc-200"
            >
              {busy ? "Adding…" : "Download All"}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}
