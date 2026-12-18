import type { DetectedDomMedia, MediaElementType, PlaybackState } from "./types";

const TRACKED_EVENTS = [
  "play",
  "playing",
  "pause",
  "ended",
  "loadedmetadata",
  "durationchange",
  "emptied",
] as const;

export function isDownloadableHttpUrl(raw: string | null | undefined): boolean {
  if (!raw || typeof raw !== "string") return false;
  const trimmed = raw.trim();
  if (!trimmed) return false;
  try {
    const parsed = new URL(trimmed);
    return parsed.protocol === "http:" || parsed.protocol === "https:";
  } catch {
    return false;
  }
}

export function resolveCandidateUrl(raw: string | null | undefined, baseHref: string): string {
  if (!raw || !raw.trim()) return "";
  try {
    return new URL(raw.trim(), baseHref).href;
  } catch {
    return raw.trim();
  }
}

export function resolveElementSource(el: HTMLMediaElement, pageUrl: string): {
  sourceUrl: string;
  mimeType: string | null;
} {
  const candidates: Array<{ src: string | null; type: string | null }> = [
    { src: el.currentSrc || el.getAttribute("src"), type: null },
  ];

  const sources = el.querySelectorAll("source");
  sources.forEach((s) => {
    candidates.push({
      src: s.getAttribute("src") || s.src || null,
      type: s.getAttribute("type") || null,
    });
  });

  for (const cand of candidates) {
    if (!cand.src) continue;
    const resolved = resolveCandidateUrl(cand.src, pageUrl);
    if (resolved) {
      return { sourceUrl: resolved, mimeType: cand.type };
    }
  }

  return { sourceUrl: "", mimeType: null };
}

export function extractThumbnailUrl(el: HTMLMediaElement, doc: Document, pageUrl: string): string | null {
  if (el instanceof HTMLVideoElement) {
    const poster = el.getAttribute("poster");
    if (poster) {
      const resolved = resolveCandidateUrl(poster, pageUrl);
      if (isDownloadableHttpUrl(resolved)) return resolved;
    }
  }

  const metaSelectors = [
    'meta[property="og:image"]',
    'meta[name="og:image"]',
    'meta[name="twitter:image"]',
  ];
  for (const sel of metaSelectors) {
    const content = doc.querySelector(sel)?.getAttribute("content");
    if (content) {
      const resolved = resolveCandidateUrl(content, pageUrl);
      if (isDownloadableHttpUrl(resolved)) return resolved;
    }
  }
  return null;
}

export function extractMediaTitle(el: HTMLMediaElement, doc: Document, fallbackUrl: string): string {
  const attrTitle =
    el.getAttribute("aria-label")?.trim() ||
    el.getAttribute("title")?.trim() ||
    el.dataset?.title?.trim();
  if (attrTitle) return attrTitle;

  const docTitle = doc.title?.trim();
  if (docTitle) return docTitle;

  try {
    const u = new URL(fallbackUrl);
    const tail = u.pathname.split("/").filter(Boolean).pop();
    return tail || u.hostname;
  } catch {
    return "Media Stream";
  }
}

export function determinePlaybackState(el: HTMLMediaElement): PlaybackState {
  if (el.ended) return "ended";
  if (!el.paused) return "playing";
  if (el.currentTime > 0) return "paused";
  return "ready";
}

export function snapshotMediaElement(
  el: HTMLMediaElement,
  elementKey: string,
  doc: Document
): DetectedDomMedia {
  const pageUrl = doc.location?.href || "about:blank";
  const { sourceUrl, mimeType } = resolveElementSource(el, pageUrl);
  const mediaType: MediaElementType = el.tagName.toLowerCase() === "audio" ? "audio" : "video";
  const durationSeconds =
    typeof el.duration === "number" && Number.isFinite(el.duration) && el.duration > 0
      ? el.duration
      : null;
  const hasDrmKeys = Boolean((el as HTMLMediaElement & { mediaKeys?: unknown }).mediaKeys);

  return {
    elementKey,
    mediaType,
    sourceUrl,
    pageUrl,
    title: extractMediaTitle(el, doc, sourceUrl || pageUrl),
    thumbnailUrl: extractThumbnailUrl(el, doc, pageUrl),
    durationSeconds,
    playbackState: determinePlaybackState(el),
    isBlob: sourceUrl.startsWith("blob:") || sourceUrl.startsWith("mediasource:"),
    hasDrmKeys,
    mimeType,
  };
}

export function snapshotSignature(s: DetectedDomMedia): string {
  return JSON.stringify([
    s.pageUrl,
    s.sourceUrl,
    s.title,
    s.thumbnailUrl,
    s.durationSeconds ? Math.round(s.durationSeconds) : null,
    s.playbackState,
    s.hasDrmKeys,
    s.mimeType,
  ]);
}

export interface MediaObserverHandle {
  disconnect: () => void;
  rescan: () => void;
}

/**
 * Observes all current and future HTML5 `<video>` and `<audio>` elements in `doc`,
 * emitting deduplicated metadata snapshots when elements load, start playing, pause, or end.
 */
export function observeDocumentMedia(
  doc: Document,
  onSnapshot: (snap: DetectedDomMedia) => void,
  onRemoved?: (elementKey: string) => void
): MediaObserverHandle {
  let seq = 0;
  const keys = new WeakMap<HTMLMediaElement, string>();
  const lastSignatures = new Map<string, string>();
  const attached = new Set<HTMLMediaElement>();
  const cleanups: Array<() => void> = [];

  const getKey = (el: HTMLMediaElement): string => {
    let key = keys.get(el);
    if (!key) {
      seq += 1;
      key = `dom-media-${seq}`;
      keys.set(el, key);
    }
    return key;
  };

  const emitSnapshot = (el: HTMLMediaElement) => {
    const key = getKey(el);
    const snap = snapshotMediaElement(el, key, doc);
    if (!snap.sourceUrl && snap.playbackState === "ready") {
      return;
    }
    const sig = snapshotSignature(snap);
    if (lastSignatures.get(key) === sig) return;
    lastSignatures.set(key, sig);
    onSnapshot(snap);
  };

  const attachElement = (el: HTMLMediaElement) => {
    if (attached.has(el)) {
      emitSnapshot(el);
      return;
    }
    attached.add(el);
    const onEvent = () => emitSnapshot(el);
    for (const evName of TRACKED_EVENTS) {
      el.addEventListener(evName, onEvent, { passive: true });
    }
    cleanups.push(() => {
      for (const evName of TRACKED_EVENTS) {
        el.removeEventListener(evName, onEvent);
      }
    });
    emitSnapshot(el);
  };

  const scan = () => {
    const nodes = doc.querySelectorAll("video, audio");
    const alive = new Set<HTMLMediaElement>();
    nodes.forEach((node) => {
      if (node instanceof HTMLMediaElement || (node.tagName && /^(VIDEO|AUDIO)$/i.test(node.tagName))) {
        const mediaEl = node as HTMLMediaElement;
        alive.add(mediaEl);
        attachElement(mediaEl);
      }
    });

    attached.forEach((existing) => {
      if (!alive.has(existing)) {
        const key = keys.get(existing);
        attached.delete(existing);
        if (key) {
          lastSignatures.delete(key);
          onRemoved?.(key);
        }
      }
    });
  };

  const root = doc.documentElement || doc.body;
  let observer: MutationObserver | null = null;
  if (root && typeof MutationObserver !== "undefined") {
    observer = new MutationObserver((mutations) => {
      let needsScan = false;
      for (const m of mutations) {
        if (m.type === "childList") {
          needsScan = true;
          break;
        }
        if (m.type === "attributes" && m.target instanceof Element) {
          const tag = m.target.tagName.toLowerCase();
          if (tag === "video" || tag === "audio") {
            attachElement(m.target as HTMLMediaElement);
          } else if (tag === "source" && m.target.parentElement) {
            const p = m.target.parentElement;
            if (p.tagName.toLowerCase() === "video" || p.tagName.toLowerCase() === "audio") {
              attachElement(p as HTMLMediaElement);
            }
          }
        }
      }
      if (needsScan) scan();
    });
    observer.observe(root, {
      childList: true,
      subtree: true,
      attributes: true,
      attributeFilter: ["src", "poster", "title", "aria-label"],
    });
  }

  const win = doc.defaultView;
  if (win) {
    const onRouteChange = () => scan();
    for (const navEv of ["popstate", "hashchange", "yt-navigate-finish"]) {
      win.addEventListener(navEv, onRouteChange, { passive: true });
    }
    cleanups.push(() => {
      for (const navEv of ["popstate", "hashchange", "yt-navigate-finish"]) {
        win.removeEventListener(navEv, onRouteChange);
      }
    });
  }

  scan();

  return {
    rescan: scan,
    disconnect: () => {
      observer?.disconnect();
      for (const fn of cleanups) fn();
      cleanups.length = 0;
      attached.clear();
      lastSignatures.clear();
    },
  };
}
