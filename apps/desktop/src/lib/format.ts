export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes < 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let val = bytes;
  let idx = 0;
  while (val >= 1024 && idx + 1 < units.length) {
    val /= 1024;
    idx++;
  }
  return idx === 0 ? `${Math.round(val)} B` : `${val.toFixed(1)} ${units[idx]}`;
}

export function formatSpeed(bps: number): string {
  if (!bps || bps <= 0) return "0 B/s";
  return `${formatBytes(bps)}/s`;
}

export function formatEta(seconds: number | null): string {
  if (seconds === null || !Number.isFinite(seconds) || seconds < 0) return "—";
  if (seconds < 60) return `${Math.round(seconds)}s`;
  const mins = Math.floor(seconds / 60);
  const secs = Math.round(seconds % 60);
  if (mins < 60) return `${mins}m ${secs}s`;
  const hrs = Math.floor(mins / 60);
  return `${hrs}h ${mins % 60}m`;
}

export function extractHost(url: string): string {
  try {
    return new URL(url).host;
  } catch {
    return url;
  }
}

export function formatShortDate(iso: string): string {
  try {
    const d = new Date(iso);
    return d.toLocaleDateString(undefined, {
      day: "2-digit",
      month: "2-digit",
      year: "numeric",
    });
  } catch {
    return "—";
  }
}

export function extractFileBadge(fileName: string | null): {
  label: string;
  bg: string;
  text: string;
  border: string;
} {
  const ext = (fileName?.split(".").pop() || "FILE").toUpperCase().slice(0, 4);
  if (["PDF"].includes(ext)) {
    return {
      label: ext,
      bg: "bg-orange-500/10",
      text: "text-orange-300",
      border: "border-orange-400/35",
    };
  }
  if (["DOC", "DOCX", "TXT", "MD", "CSV"].includes(ext)) {
    return {
      label: ext,
      bg: "bg-sky-500/10",
      text: "text-sky-300",
      border: "border-sky-400/35",
    };
  }
  if (["JPG", "JPEG", "PNG", "WEBP", "SVG"].includes(ext)) {
    return {
      label: ext,
      bg: "bg-rose-500/10",
      text: "text-rose-300",
      border: "border-rose-400/35",
    };
  }
  if (["ZIP", "7Z", "RAR", "TAR", "GZ", "ISO"].includes(ext)) {
    return {
      label: ext,
      bg: "bg-amber-500/10",
      text: "text-amber-300",
      border: "border-amber-400/35",
    };
  }
  if (["MP4", "MKV", "WEBM", "MOV", "MP3", "FLAC", "TS"].includes(ext)) {
    return {
      label: ext,
      bg: "bg-cyan-500/10",
      text: "text-cyan-300",
      border: "border-cyan-400/35",
    };
  }
  if (["EXE", "MSI", "DEB", "DMG"].includes(ext)) {
    return {
      label: ext,
      bg: "bg-emerald-500/10",
      text: "text-emerald-300",
      border: "border-emerald-400/35",
    };
  }
  return {
    label: ext || "FILE",
    bg: "bg-white/[0.05]",
    text: "text-zinc-200",
    border: "border-white/20",
  };
}
