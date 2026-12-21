if (typeof importScripts === "function") {
  importScripts("media-coordinator.js");
}

const HOST_NAME = "org.avatarana.host";
const PROTOCOL_VERSION = 1;

const coordinator = new AvataranaCoordinator.TabMediaCoordinator();
const capturedDownloadIds = new Set();
const knownHistoricalIds = new Set();
const trackedDownloads = new Map();
let snapshotReady = false;
let snapshotResolve = null;
const snapshotPromise = new Promise((resolve) => {
  snapshotResolve = resolve;
});

let prefs = {
  autoDetectMedia: true,
  promptOnDownload: true,
  disabledHosts: [],
};

function syncBrowserDownloadUi(promptEnabled) {
  if (!chrome.downloads?.setUiOptions) return;
  try {
    chrome.downloads.setUiOptions({ enabled: !promptEnabled }, () => {
      void chrome.runtime.lastError;
    });
  } catch {
    // Ignore if browser does not expose setUiOptions.
  }
}

function initDownloadHistorySnapshot() {
  chrome.downloads.search({}, (items) => {
    for (const item of items || []) {
      knownHistoricalIds.add(item.id);
    }
    snapshotReady = true;
    if (snapshotResolve) {
      snapshotResolve();
      snapshotResolve = null;
    }
  });
}

initDownloadHistorySnapshot();

function loadPrefs() {
  chrome.storage.local.get(
    {
      autoDetectMedia: true,
      promptOnDownload: true,
      disabledHosts: [],
    },
    (res) => {
      prefs = {
        autoDetectMedia: res.autoDetectMedia !== false,
        promptOnDownload: res.promptOnDownload !== false,
        disabledHosts: Array.isArray(res.disabledHosts) ? res.disabledHosts : [],
      };
      syncBrowserDownloadUi(prefs.promptOnDownload);
    }
  );
}

loadPrefs();

chrome.storage.onChanged.addListener((changes, area) => {
  if (area !== "local") return;
  if (changes.autoDetectMedia) {
    prefs.autoDetectMedia = changes.autoDetectMedia.newValue !== false;
  }
  if (changes.promptOnDownload) {
    prefs.promptOnDownload = changes.promptOnDownload.newValue !== false;
    syncBrowserDownloadUi(prefs.promptOnDownload);
  }
  if (changes.disabledHosts) {
    prefs.disabledHosts = Array.isArray(changes.disabledHosts.newValue)
      ? changes.disabledHosts.newValue
      : [];
  }
});

function hostnameFromUrl(rawUrl) {
  try {
    return new URL(rawUrl).hostname;
  } catch {
    return "";
  }
}

function isUrlOnDisabledHost(rawUrl) {
  const host = hostnameFromUrl(rawUrl);
  return Boolean(host && prefs.disabledHosts.includes(host));
}

function nextId() {
  return crypto.randomUUID ? crypto.randomUUID() : `${Date.now()}-${Math.random()}`;
}

function sendToNative(type, payload = {}) {
  const envelope = {
    version: PROTOCOL_VERSION,
    id: nextId(),
    type,
    payload,
  };
  if (typeof browser !== "undefined" && browser.runtime?.sendNativeMessage) {
    return browser.runtime.sendNativeMessage(HOST_NAME, envelope).then((response) => {
      if (!response || !response.ok) {
        throw new Error(response?.error?.message || "Native host error");
      }
      return response.result;
    });
  }
  return new Promise((resolve, reject) => {
    chrome.runtime.sendNativeMessage(HOST_NAME, envelope, (response) => {
      if (chrome.runtime.lastError) {
        reject(new Error(chrome.runtime.lastError.message));
        return;
      }
      if (!response || !response.ok) {
        reject(new Error(response?.error?.message || "Native host error"));
        return;
      }
      resolve(response.result);
    });
  });
}

function pushTabMediaUpdate(tabId) {
  if (tabId < 0) return;
  const items = coordinator.getMergedTabItems(tabId);
  chrome.tabs.sendMessage(
    tabId,
    { kind: "tab_media_updated", items },
    () => {
      void chrome.runtime.lastError;
    }
  );
}

function notifyDownloadState(title, message) {
  if (!chrome.notifications?.create) return;
  try {
    chrome.notifications.create({
      type: "basic",
      iconUrl: "icons/icon128.png",
      title,
      message,
    });
  } catch {
    // Ignore optional notification failure.
  }
}

function trackDownloadProgress({ downloadId, mediaUrl, tabId, fileName }) {
  if (!downloadId || trackedDownloads.has(downloadId)) return;

  const timer = setInterval(async () => {
    try {
      const st = await sendToNative("get_download_status", { downloadId });
      const payload = {
        downloadId,
        mediaUrl,
        fileName: st.fileName || fileName || "Media download",
        status: st.status,
        downloadedBytes: st.downloadedBytes || 0,
        totalBytes: st.totalBytes ?? null,
        speedBps: st.speedBps || 0,
        etaSeconds: st.etaSeconds ?? null,
        outputPath: st.outputPath || null,
        errorMessage: st.errorMessage || null,
      };

      if (tabId >= 0) {
        chrome.tabs.sendMessage(
          tabId,
          { kind: "download_progress_updated", download: payload },
          () => {
            void chrome.runtime.lastError;
          }
        );
      }

      if (
        st.status === "completed" ||
        st.status === "failed" ||
        st.status === "cancelled"
      ) {
        clearInterval(timer);
        trackedDownloads.delete(downloadId);
        if (st.status === "completed") {
          notifyDownloadState(
            "Avatarana Download Complete",
            `${payload.fileName} saved cleanly.`
          );
        } else if (st.status === "failed") {
          notifyDownloadState(
            "Avatarana Download Failed",
            payload.errorMessage || `${payload.fileName} failed.`
          );
        }
      }
    } catch {
      clearInterval(timer);
      trackedDownloads.delete(downloadId);
    }
  }, 600);

  trackedDownloads.set(downloadId, timer);
}

// Observe outgoing media/manifest requests passively (zero blocking or header mutation).
chrome.webRequest.onBeforeRequest.addListener(
  (details) => {
    if (!prefs.autoDetectMedia || details.tabId < 0) return;
    const initiator = details.initiator || details.documentUrl || "";
    if (initiator && isUrlOnDisabledHost(initiator)) return;

    const changed = coordinator.recordNetworkMedia(details.tabId, {
      url: details.url,
      pageUrl: details.documentUrl || details.initiator || null,
      requestType: details.type,
      contentType: null,
    });
    if (changed) {
      pushTabMediaUpdate(details.tabId);
    }
  },
  { urls: ["http://*/*", "https://*/*"] }
);

chrome.webRequest.onHeadersReceived.addListener(
  (details) => {
    if (!prefs.autoDetectMedia || details.tabId < 0) return;
    if (details.statusCode && details.statusCode >= 400) return;
    const initiator = details.initiator || details.documentUrl || "";
    if (initiator && isUrlOnDisabledHost(initiator)) return;

    const ctHeader = details.responseHeaders?.find(
      (h) => h.name && h.name.toLowerCase() === "content-type"
    );
    const contentType = ctHeader?.value || null;
    if (!contentType) return;

    const changed = coordinator.recordNetworkMedia(details.tabId, {
      url: details.url,
      pageUrl: details.documentUrl || details.initiator || null,
      requestType: details.type,
      contentType,
    });
    if (changed) {
      pushTabMediaUpdate(details.tabId);
    }
  },
  { urls: ["http://*/*", "https://*/*"] },
  ["responseHeaders"]
);

chrome.tabs.onRemoved.addListener((tabId) => {
  coordinator.clearTab(tabId);
});

chrome.tabs.onUpdated.addListener((tabId, changeInfo) => {
  if (changeInfo.status === "loading" && changeInfo.url) {
    coordinator.clearTab(tabId);
  }
});

chrome.runtime.onInstalled.addListener(() => {
  initDownloadHistorySnapshot();
  chrome.storage.local.get(
    { autoDetectMedia: true, promptOnDownload: true, disabledHosts: [] },
    (res) => {
      chrome.storage.local.set({
        captureAll: false,
        autoDetectMedia: res.autoDetectMedia !== false,
        promptOnDownload: res.promptOnDownload !== false,
        disabledHosts: Array.isArray(res.disabledHosts) ? res.disabledHosts : [],
      });
      syncBrowserDownloadUi(res.promptOnDownload !== false);
    }
  );

  chrome.contextMenus.removeAll(() => {
    chrome.contextMenus.create({
      id: "avatarana-download-link",
      title: "Download with Avatarana",
      contexts: ["link", "video", "audio", "image"],
    });
    chrome.contextMenus.create({
      id: "avatarana-probe-media",
      title: "Inspect Media Stream in Avatarana",
      contexts: ["link", "video", "audio", "page"],
    });
  });
});

function derivePendingFilename(item, targetUrl) {
  const fromItem = item.filename ? item.filename.split(/[\\/]/).pop() : "";
  if (fromItem) return fromItem;
  try {
    const seg = new URL(targetUrl).pathname.split("/").filter(Boolean).pop();
    return seg ? decodeURIComponent(seg) : "";
  } catch {
    return "";
  }
}

async function captureBrowserDownload(item, isFilenameUpdate) {
  await snapshotPromise;

  if (capturedDownloadIds.has(item.id)) {
    if (isFilenameUpdate) {
      const targetUrl = item.finalUrl || item.url;
      if (!targetUrl) return;
      const rawName = derivePendingFilename(item, targetUrl);
      sendToNative("update_download_prompt", {
        browserDownloadId: item.id,
        url: targetUrl,
        fileName: rawName || null,
        fileSize: item.fileSize > 0 ? item.fileSize : null,
        mime: item.mime || null,
        referrer: item.referrer || null,
      }).catch(() => {});
    }
    return;
  }

  if (
    !AvataranaCoordinator.shouldPromptForDownload(item, {
      promptOnDownload: prefs.promptOnDownload,
      snapshotReady,
      knownHistoricalIds,
      ownExtensionId: chrome.runtime.id,
      nowMs: Date.now(),
    })
  ) {
    return;
  }

  syncBrowserDownloadUi(true);
  capturedDownloadIds.add(item.id);
  knownHistoricalIds.add(item.id);

  const targetUrl = item.finalUrl || item.url;
  const rawName = derivePendingFilename(item, targetUrl);

  chrome.downloads.pause(item.id, () => {
    void chrome.runtime.lastError;
  });

  try {
    const res = await sendToNative("prompt_download", {
      browserDownloadId: item.id,
      url: targetUrl,
      fileName: rawName || null,
      fileSize: item.fileSize > 0 ? item.fileSize : null,
      mime: item.mime || null,
      referrer: item.referrer || null,
    });
    if (res?.promptedInDesktop) {
      chrome.downloads.cancel(item.id, () => {
        void chrome.runtime.lastError;
        chrome.downloads.erase({ id: item.id }, () => {
          void chrome.runtime.lastError;
        });
      });
    } else {
      chrome.downloads.resume(item.id, () => {
        void chrome.runtime.lastError;
      });
    }
  } catch {
    chrome.downloads.resume(item.id, () => {
      void chrome.runtime.lastError;
    });
  }
}

chrome.downloads.onCreated.addListener((item) => {
  void captureBrowserDownload(item, false);
});

chrome.downloads.onDeterminingFilename.addListener((item) => {
  void captureBrowserDownload(item, true);
});

chrome.contextMenus.onClicked.addListener(async (info, tab) => {
  const targetUrl = info.linkUrl || info.srcUrl || info.pageUrl;
  if (!targetUrl || !/^https?:/i.test(targetUrl)) return;

  try {
    if (info.menuItemId === "avatarana-probe-media") {
      const res = await sendToNative("detect_media", {
        url: targetUrl,
        pageUrl: tab?.url || null,
        title: tab?.title || null,
      });
      if (tab?.id >= 0) {
        coordinator.setProbeResult(tab.id, targetUrl, res);
        pushTabMediaUpdate(tab.id);
      }
    } else if (info.menuItemId === "avatarana-download-link") {
      await sendToNative("add_download", {
        url: targetUrl,
        pageUrl: tab?.url || null,
        referrer: tab?.url || null,
        openMini: true,
      });
    }
  } catch (err) {
    console.warn("Avatarana context action failed:", err);
  }
});

chrome.runtime.onMessage.addListener((msg, sender, sendResponse) => {
  if (msg?.kind === "ping") {
    sendToNative("ping")
      .then((result) => sendResponse({ ok: true, result }))
      .catch((err) => sendResponse({ ok: false, error: err.message }));
    return true;
  }

  if (msg?.kind === "list_recent") {
    sendToNative("list_recent")
      .then((result) => sendResponse({ ok: true, result }))
      .catch((err) => sendResponse({ ok: false, error: err.message }));
    return true;
  }

  if (msg?.kind === "send_url") {
    sendToNative("add_download", {
      url: msg.url,
      fileName: msg.fileName || null,
      pageUrl: msg.pageUrl || null,
      referrer: msg.pageUrl || null,
    })
      .then((result) => sendResponse({ ok: true, result }))
      .catch((err) => sendResponse({ ok: false, error: err.message }));
    return true;
  }

  if (msg?.kind === "dom_media_snapshot") {
    const tabId = sender.tab?.id ?? -1;
    if (tabId >= 0 && prefs.autoDetectMedia && !isUrlOnDisabledHost(msg.snapshot?.pageUrl)) {
      coordinator.recordDomSnapshot(tabId, msg.snapshot);
      pushTabMediaUpdate(tabId);
    }
    sendResponse({ ok: true });
    return false;
  }

  if (msg?.kind === "dom_media_removed") {
    const tabId = sender.tab?.id ?? -1;
    if (tabId >= 0 && coordinator.removeDomElement(tabId, msg.elementKey)) {
      pushTabMediaUpdate(tabId);
    }
    sendResponse({ ok: true });
    return false;
  }

  if (msg?.kind === "get_content_tab_media") {
    const tabId = sender.tab?.id ?? -1;
    const items = tabId >= 0 && prefs.autoDetectMedia ? coordinator.getMergedTabItems(tabId) : [];
    sendResponse({ ok: true, items });
    return false;
  }

  if (msg?.kind === "probe_media") {
    const senderTabId = sender.tab?.id ?? -1;
    sendToNative("detect_media", {
      url: msg.url,
      pageUrl: msg.pageUrl || null,
      title: msg.title || null,
      mediaType: msg.mediaType || null,
    })
      .then((result) => {
        if (senderTabId >= 0) {
          coordinator.setProbeResult(senderTabId, msg.url, result);
          pushTabMediaUpdate(senderTabId);
        } else {
          chrome.tabs.query({ active: true, currentWindow: true }, (tabs) => {
            const activeId = tabs?.[0]?.id ?? -1;
            if (activeId >= 0) {
              coordinator.setProbeResult(activeId, msg.url, result);
              pushTabMediaUpdate(activeId);
            }
          });
        }
        sendResponse({ ok: true, result });
      })
      .catch((err) => sendResponse({ ok: false, error: err.message }));
    return true;
  }

  if (msg?.kind === "download_media") {
    const tabId = sender.tab?.id ?? -1;
    sendToNative("download_media", {
      assetId: msg.assetId || null,
      formatId: msg.formatId || null,
      url: msg.url || null,
      fileName: msg.fileName || null,
      pageUrl: msg.pageUrl || null,
      referrer: msg.pageUrl || null,
      mediaType: msg.mediaType || null,
      clipStart: msg.clipStart || null,
      clipEnd: msg.clipEnd || null,
      openMini: true,
    })
      .then((result) => {
        if (result?.downloadId) {
          trackDownloadProgress({
            downloadId: result.downloadId,
            mediaUrl: msg.mediaUrlKey || msg.url,
            tabId,
            fileName: result.fileName || msg.fileName,
          });
        }
        sendResponse({ ok: true, result });
      })
      .catch((err) => sendResponse({ ok: false, error: err.message }));
    return true;
  }

  if (msg?.kind === "get_tab_media") {
    chrome.tabs.query({ active: true, currentWindow: true }, (tabs) => {
      const tab = tabs?.[0];
      const items = tab ? coordinator.getMergedTabItems(tab.id) : [];
      sendResponse({ ok: true, tabUrl: tab?.url || null, items });
    });
    return true;
  }

  if (msg?.kind === "clear_tab_media") {
    chrome.tabs.query({ active: true, currentWindow: true }, (tabs) => {
      const tab = tabs?.[0];
      if (tab) {
        coordinator.clearTab(tab.id);
        pushTabMediaUpdate(tab.id);
      }
      sendResponse({ ok: true });
    });
    return true;
  }

  return false;
});
