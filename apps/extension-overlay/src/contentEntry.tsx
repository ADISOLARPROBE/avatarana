import { StrictMode, useCallback, useEffect, useState } from "react";
import { createRoot, type Root } from "react-dom/client";
import { FloatingPanel } from "./FloatingPanel";
import { observeDocumentMedia, snapshotMediaElement } from "./mediaDetector";
import { PANEL_CSS } from "./panelStyles";
import type {
  ActivePanelDownload,
  DetectedMediaItem,
  MediaFormatOption,
} from "./types";

function ContentOverlayApp({ initialItems }: { initialItems: DetectedMediaItem[] }) {
  const hostname = window.location.hostname;
  const [items, setItems] = useState<DetectedMediaItem[]>(initialItems);
  const [dismissed, setDismissed] = useState(false);
  const [disabledHost, setDisabledHost] = useState(false);
  const [downloadsByUrl, setDownloadsByUrl] = useState<Record<string, ActivePanelDownload>>({});

  useEffect(() => {
    chrome.storage.local.get({ disabledHosts: [] }, (res) => {
      const list = Array.isArray(res.disabledHosts) ? res.disabledHosts : [];
      if (hostname && list.includes(hostname)) {
        setDisabledHost(true);
      }
    });

    const onStorageChange = (
      changes: Record<string, chrome.storage.StorageChange>,
      area: string
    ) => {
      if (area === "local" && changes.disabledHosts && hostname) {
        const next = Array.isArray(changes.disabledHosts.newValue)
          ? changes.disabledHosts.newValue
          : [];
        setDisabledHost(next.includes(hostname));
      }
    };
    chrome.storage.onChanged.addListener(onStorageChange);
    return () => chrome.storage.onChanged.removeListener(onStorageChange);
  }, [hostname]);

  useEffect(() => {
    const onMessage = (msg: {
      kind?: string;
      items?: DetectedMediaItem[];
      download?: ActivePanelDownload;
    }) => {
      if (msg?.kind === "tab_media_updated" && Array.isArray(msg.items)) {
        setItems(msg.items);
        if (msg.items.some((i) => i.playbackState === "playing")) {
          setDismissed(false);
        }
      } else if (msg?.kind === "download_progress_updated" && msg.download) {
        const dl = msg.download;
        setDownloadsByUrl((prev) => ({
          ...prev,
          [dl.mediaUrl]: dl,
        }));
      }
    };
    chrome.runtime.onMessage.addListener(onMessage);

    chrome.runtime.sendMessage({ kind: "get_content_tab_media" }, (resp) => {
      if (chrome.runtime.lastError) return;
      if (Array.isArray(resp?.items)) {
        setItems(resp.items);
      }
    });

    return () => chrome.runtime.onMessage.removeListener(onMessage);
  }, []);

  const handleProbeFormats = useCallback((item: DetectedMediaItem) => {
    const inspectUrl = item.isBlobOnly ? item.pageUrl : item.url;
    setItems((prev) =>
      prev.map((i) => (i.id === item.id ? { ...i, probing: true, probeError: null } : i))
    );
    chrome.runtime.sendMessage(
      {
        kind: "probe_media",
        url: inspectUrl,
        pageUrl: item.pageUrl,
        title: item.title,
        mediaType: item.mediaType,
      },
      (resp) => {
        if (chrome.runtime.lastError || !resp?.ok) {
          const errMsg =
            resp?.error || chrome.runtime.lastError?.message || "Media inspection failed";
          setItems((prev) =>
            prev.map((i) =>
              i.id === item.id ? { ...i, probing: false, probeError: errMsg } : i
            )
          );
          return;
        }
        const res = resp.result;
        setItems((prev) =>
          prev.map((i) =>
            i.id === item.id
              ? {
                  ...i,
                  probing: false,
                  assetId: res.assetId ?? null,
                  isDrmProtected: Boolean(res.isDrmProtected),
                  formats: Array.isArray(res.formats) ? res.formats : [],
                  probeError: null,
                }
              : i
          )
        );
      }
    );
  }, []);

  const handleDownload = useCallback(
    (
      item: DetectedMediaItem,
      format: MediaFormatOption | null,
      audioOnly: boolean,
      clipStart?: string,
      clipEnd?: string
    ) => {
      setDownloadsByUrl((prev) => ({
        ...prev,
        [item.url]: {
          downloadId: "pending",
          mediaUrl: item.url,
          fileName: item.title,
          status: "queued",
          downloadedBytes: 0,
          totalBytes: null,
          speedBps: 0,
          etaSeconds: null,
        },
      }));

      chrome.runtime.sendMessage(
        {
          kind: "download_media",
          assetId: item.assetId || null,
          formatId: format?.formatId || null,
          url: format?.streamUrl || (item.isBlobOnly ? item.pageUrl : item.url),
          fileName: item.title || null,
          pageUrl: item.pageUrl || window.location.href,
          mediaType: audioOnly || format?.isAudioOnly ? "audio" : item.mediaType,
          mediaUrlKey: item.url,
          clipStart: clipStart || null,
          clipEnd: clipEnd || null,
        },
        (resp) => {
          if (chrome.runtime.lastError || !resp?.ok) {
            const errMsg =
              resp?.error || chrome.runtime.lastError?.message || "Failed starting download";
            setDownloadsByUrl((prev) => ({
              ...prev,
              [item.url]: {
                downloadId: "error",
                mediaUrl: item.url,
                fileName: item.title,
                status: "failed",
                downloadedBytes: 0,
                totalBytes: null,
                speedBps: 0,
                etaSeconds: null,
                errorMessage: errMsg,
              },
            }));
            return;
          }
          setDownloadsByUrl((prev) => ({
            ...prev,
            [item.url]: {
              downloadId: resp.result.downloadId,
              mediaUrl: item.url,
              fileName: resp.result.fileName ?? item.title,
              status: resp.result.status || "downloading",
              downloadedBytes: 0,
              totalBytes: null,
              speedBps: 0,
              etaSeconds: null,
            },
          }));
        }
      );
    },
    []
  );

  const handleDisableSite = useCallback((host: string) => {
    if (!host) return;
    chrome.storage.local.get({ disabledHosts: [] }, (res) => {
      const prev = Array.isArray(res.disabledHosts) ? res.disabledHosts : [];
      if (!prev.includes(host)) {
        chrome.storage.local.set({ disabledHosts: [...prev, host] });
      }
      setDisabledHost(true);
    });
  }, []);

  if (dismissed || disabledHost || items.length === 0) {
    return null;
  }

  return (
    <FloatingPanel
      hostname={hostname}
      items={items}
      downloadsByUrl={downloadsByUrl}
      initialExpanded={false}
      onProbeFormats={handleProbeFormats}
      onDownload={handleDownload}
      onDismiss={() => setDismissed(true)}
      onDisableSite={handleDisableSite}
    />
  );
}

function bootstrapContentOverlay() {
  if (typeof window === "undefined" || !document) return;
  if (window.top !== window.self) {
    // Wait: iframes (e.g. embedded HTML5 players) can still report DOM media to background
    // so the top-frame Floating Panel shows them seamlessly!
  }

  let reactRoot: Root | null = null;
  let hostEl: HTMLElement | null = null;

  const ensureMounted = () => {
    if (window.top !== window.self) return;
    if (hostEl && reactRoot) return;
    hostEl = document.getElementById("avatarana-floating-host");
    if (!hostEl) {
      hostEl = document.createElement("div");
      hostEl.id = "avatarana-floating-host";
      (document.body || document.documentElement).appendChild(hostEl);
    }
    const shadow = hostEl.shadowRoot || hostEl.attachShadow({ mode: "open" });
    if (!shadow.querySelector("style")) {
      const style = document.createElement("style");
      style.textContent = PANEL_CSS;
      shadow.appendChild(style);
    }
    let container = shadow.getElementById("avatarana-shadow-root");
    if (!container) {
      container = document.createElement("div");
      container.id = "avatarana-shadow-root";
      shadow.appendChild(container);
    }
    reactRoot = createRoot(container);
    reactRoot.render(
      <StrictMode>
        <ContentOverlayApp initialItems={[]} />
      </StrictMode>
    );
  };

  // Mount top-frame listener early so background-detected HLS/DASH streams render even without DOM events.
  if (window.top === window.self) {
    ensureMounted();
  }

  const handle = observeDocumentMedia(
    document,
    (snap) => {
      chrome.runtime.sendMessage({ kind: "dom_media_snapshot", snapshot: snap }, () => {
        void chrome.runtime.lastError;
      });
    },
    (removedKey) => {
      chrome.runtime.sendMessage({ kind: "dom_media_removed", elementKey: removedKey }, () => {
        void chrome.runtime.lastError;
      });
    }
  );

  // If media elements already exist cleanly at script attach time, push immediate snapshot.
  const existing = document.querySelectorAll("video, audio");
  existing.forEach((node, idx) => {
    if (node instanceof HTMLMediaElement) {
      const snap = snapshotMediaElement(node, `dom-init-${idx}`, document);
      if (snap.sourceUrl) {
        chrome.runtime.sendMessage({ kind: "dom_media_snapshot", snapshot: snap }, () => {
          void chrome.runtime.lastError;
        });
      }
    }
  });

  window.addEventListener("beforeunload", () => {
    handle.disconnect();
  });
}

bootstrapContentOverlay();
