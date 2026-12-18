(function (root, factory) {
  if (typeof module === "object" && module.exports) {
    module.exports = factory();
  } else {
    root.AvataranaCoordinator = factory();
  }
})(typeof globalThis !== "undefined" ? globalThis : self, function () {
  const MEDIA_EXT_REGEX =
    /\.(m3u8|mpd|mp4|mkv|webm|mov|mp3|flac|wav|m4a|aac|ogg|opus)(\?|$)/i;
  const SEGMENT_URL_REGEX =
    /\.(ts|m4s|cmfv|cmfa)(\?|$)|([/_-])(seg|segment|chunk|frag|fragment)[_-]?\d+/i;
  const AUDIO_EXT_REGEX = /\.(mp3|flac|wav|m4a|aac|ogg|opus)(\?|$)/i;

  function isValidHttpUrl(raw) {
    if (!raw || typeof raw !== "string") return false;
    try {
      const u = new URL(raw);
      return u.protocol === "http:" || u.protocol === "https:";
    } catch {
      return false;
    }
  }

  function shouldPromptForDownload(item, ctx) {
    if (!item || !ctx) return false;
    if (!ctx.promptOnDownload || !ctx.snapshotReady) return false;
    if (ctx.knownHistoricalIds && ctx.knownHistoricalIds.has(item.id)) return false;
    if (ctx.ownExtensionId && item.byExtensionId === ctx.ownExtensionId) return false;
    if (item.state !== "in_progress") return false;

    const nowMs = typeof ctx.nowMs === "number" ? ctx.nowMs : Date.now();
    const startMs = Date.parse(item.startTime);
    if (!Number.isFinite(startMs) || nowMs - startMs > 20000) return false;

    const targetUrl = item.finalUrl || item.url;
    return isValidHttpUrl(targetUrl);
  }

  function normalizeMediaUrl(raw) {
    try {
      const u = new URL(raw);
      u.hash = "";
      return u.href;
    } catch {
      return String(raw || "").trim();
    }
  }

  function classifyMediaKind(url, contentType) {
    const lowerUrl = String(url || "").toLowerCase();
    const mime = String(contentType || "").split(";")[0].trim().toLowerCase();

    if (lowerUrl.includes(".m3u8") || mime.includes("mpegurl")) return "HLS";
    if (lowerUrl.includes(".mpd") || mime === "application/dash+xml") return "DASH";

    const match = lowerUrl.match(MEDIA_EXT_REGEX);
    if (match) return match[1].toUpperCase();

    if (mime.startsWith("audio/")) return "AUDIO";
    if (mime.startsWith("video/")) return "VIDEO";
    return "MEDIA";
  }

  function isAudioResource(url, contentType) {
    const mime = String(contentType || "").split(";")[0].trim().toLowerCase();
    return mime.startsWith("audio/") || AUDIO_EXT_REGEX.test(String(url || ""));
  }

  function isSegmentChunkUrl(url, contentType) {
    const mime = String(contentType || "").split(";")[0].trim().toLowerCase();
    if (mime === "video/mp2t" || mime === "video/iso.segment" || mime === "audio/iso.segment") {
      return true;
    }
    return SEGMENT_URL_REGEX.test(String(url || ""));
  }

  function isDetectableMediaRequest(details) {
    const url = details?.url || "";
    if (!isValidHttpUrl(url)) return false;
    if (isSegmentChunkUrl(url, details?.contentType)) return false;

    const mime = String(details?.contentType || "").split(";")[0].trim().toLowerCase();
    if (
      mime.startsWith("video/") ||
      mime.startsWith("audio/") ||
      mime === "application/vnd.apple.mpegurl" ||
      mime === "application/x-mpegurl" ||
      mime === "application/dash+xml"
    ) {
      return true;
    }

    return details?.type === "media" || MEDIA_EXT_REGEX.test(url);
  }

  function deriveTitleFromUrl(url) {
    try {
      const u = new URL(url);
      const last = u.pathname.split("/").filter(Boolean).pop();
      return last ? decodeURIComponent(last) : u.hostname;
    } catch {
      return "Media Stream";
    }
  }

  class TabMediaCoordinator {
    constructor() {
      this.tabs = new Map();
    }

    _ensureTab(tabId) {
      let state = this.tabs.get(tabId);
      if (!state) {
        state = {
          network: new Map(),
          dom: new Map(),
          probes: new Map(),
        };
        this.tabs.set(tabId, state);
      }
      return state;
    }

    clearTab(tabId) {
      this.tabs.delete(tabId);
    }

    setProbeResult(tabId, url, probeData) {
      const state = this._ensureTab(tabId);
      const key = normalizeMediaUrl(url);
      state.probes.set(key, {
        assetId: probeData.assetId || null,
        title: probeData.title || null,
        formats: Array.isArray(probeData.formats) ? probeData.formats : [],
        isDrmProtected: Boolean(probeData.isDrmProtected),
        probeError: null,
      });
    }

    recordNetworkMedia(tabId, entry) {
      if (tabId < 0) return false;
      const url = entry?.url;
      if (!isDetectableMediaRequest({ url, type: entry.requestType, contentType: entry.contentType })) {
        return false;
      }

      const state = this._ensureTab(tabId);
      const key = normalizeMediaUrl(url);
      const existing = state.network.get(key);
      const kind = classifyMediaKind(url, entry.contentType);
      const mediaType = isAudioResource(url, entry.contentType) ? "audio" : "video";

      if (existing) {
        let changed = false;
        if (entry.contentType && !existing.mimeType) {
          existing.mimeType = entry.contentType;
          existing.kind = kind;
          existing.mediaType = mediaType;
          changed = true;
        }
        return changed;
      }

      state.network.set(key, {
        id: `net:${key}`,
        url: key,
        kind,
        mediaType,
        title: deriveTitleFromUrl(key),
        pageUrl: entry.pageUrl || key,
        thumbnailUrl: null,
        durationSeconds: null,
        playbackState: "ready",
        mimeType: entry.contentType || null,
        isBlobOnly: false,
        isDrmProtected: false,
        detectedAt: Date.now(),
      });

      if (state.network.size > 30) {
        const oldestKey = state.network.keys().next().value;
        state.network.delete(oldestKey);
      }
      return true;
    }

    recordDomSnapshot(tabId, snap) {
      if (tabId < 0 || !snap || !snap.elementKey) return false;
      const state = this._ensureTab(tabId);
      state.dom.set(snap.elementKey, {
        ...snap,
        updatedAt: Date.now(),
      });
      return true;
    }

    removeDomElement(tabId, elementKey) {
      const state = this.tabs.get(tabId);
      if (!state) return false;
      return state.dom.delete(elementKey);
    }

    getMergedTabItems(tabId) {
      const state = this.tabs.get(tabId);
      if (!state) return [];

      const byUrl = new Map();
      const domEntries = Array.from(state.dom.values());

      // Identify MSE blob DOM metadata to enrich network-observed HLS/DASH streams.
      const primaryBlobDom =
        domEntries.find((d) => d.isBlob && d.playbackState === "playing") ||
        domEntries.find((d) => d.isBlob) ||
        null;

      for (const [netUrl, netItem] of state.network.entries()) {
        const matchingDom = domEntries.find(
          (d) => !d.isBlob && normalizeMediaUrl(d.sourceUrl) === netUrl
        );
        const enrichedDom = matchingDom || (netItem.kind === "HLS" || netItem.kind === "DASH" || netItem.mediaType === "video" ? primaryBlobDom : null);
        const probe = state.probes.get(netUrl);

        const isGenericName =
          /^(master|index|playlist|manifest)(\.(m3u8|mpd))?$/i.test(netItem.title);
        const title =
          probe?.title ||
          (enrichedDom?.title && enrichedDom.title.trim()) ||
          (!isGenericName ? netItem.title : deriveTitleFromUrl(netUrl));

        byUrl.set(netUrl, {
          ...netItem,
          title,
          pageUrl: enrichedDom?.pageUrl || netItem.pageUrl,
          thumbnailUrl: enrichedDom?.thumbnailUrl || netItem.thumbnailUrl,
          durationSeconds: enrichedDom?.durationSeconds || netItem.durationSeconds,
          playbackState: enrichedDom?.playbackState || netItem.playbackState,
          isDrmProtected: Boolean(enrichedDom?.hasDrmKeys || probe?.isDrmProtected),
          assetId: probe?.assetId || null,
          formats: probe?.formats || undefined,
        });
      }

      for (const dom of domEntries) {
        if (!dom.isBlob && isValidHttpUrl(dom.sourceUrl)) {
          const norm = normalizeMediaUrl(dom.sourceUrl);
          if (!byUrl.has(norm)) {
            const probe = state.probes.get(norm);
            const kind =
              dom.mediaType === "audio" && classifyMediaKind(norm, dom.mimeType) === "MEDIA"
                ? "AUDIO"
                : classifyMediaKind(norm, dom.mimeType);
            byUrl.set(norm, {
              id: `dom:${norm}`,
              url: norm,
              kind,
              mediaType: dom.mediaType === "audio" ? "audio" : "video",
              title: probe?.title || dom.title || deriveTitleFromUrl(norm),
              pageUrl: dom.pageUrl,
              thumbnailUrl: dom.thumbnailUrl,
              durationSeconds: dom.durationSeconds,
              playbackState: dom.playbackState,
              mimeType: dom.mimeType,
              isBlobOnly: false,
              isDrmProtected: Boolean(dom.hasDrmKeys || probe?.isDrmProtected),
              detectedAt: dom.updatedAt || Date.now(),
              assetId: probe?.assetId || null,
              formats: probe?.formats || undefined,
            });
          }
        }
      }

      // Surface active MSE blob players only when no non-blob stream was observed yet.
      if (byUrl.size === 0 && primaryBlobDom) {
        const pageNorm = normalizeMediaUrl(primaryBlobDom.pageUrl);
        const probe = state.probes.get(pageNorm);
        byUrl.set(`blob:${pageNorm}`, {
          id: `blob:${pageNorm}`,
          url: primaryBlobDom.sourceUrl,
          kind: primaryBlobDom.hasDrmKeys
            ? "DRM"
            : probe?.formats?.length
              ? "VIDEO"
              : "MSE",
          mediaType: primaryBlobDom.mediaType === "audio" ? "audio" : "video",
          title: probe?.title || primaryBlobDom.title,
          pageUrl: primaryBlobDom.pageUrl,
          thumbnailUrl: primaryBlobDom.thumbnailUrl,
          durationSeconds: primaryBlobDom.durationSeconds,
          playbackState: primaryBlobDom.playbackState,
          mimeType: primaryBlobDom.mimeType,
          isBlobOnly: true,
          isDrmProtected: Boolean(primaryBlobDom.hasDrmKeys || probe?.isDrmProtected),
          detectedAt: primaryBlobDom.updatedAt || Date.now(),
          assetId: probe?.assetId || null,
          formats: probe?.formats || undefined,
        });
      }

      const items = Array.from(byUrl.values());
      items.sort((a, b) => {
        const scoreA = a.playbackState === "playing" ? 2 : a.playbackState === "paused" ? 1 : 0;
        const scoreB = b.playbackState === "playing" ? 2 : b.playbackState === "paused" ? 1 : 0;
        if (scoreA !== scoreB) return scoreB - scoreA;
        return (b.detectedAt || 0) - (a.detectedAt || 0);
      });
      return items;
    }
  }

  return {
    isValidHttpUrl,
    shouldPromptForDownload,
    normalizeMediaUrl,
    classifyMediaKind,
    isAudioResource,
    isSegmentChunkUrl,
    isDetectableMediaRequest,
    TabMediaCoordinator,
  };
});
