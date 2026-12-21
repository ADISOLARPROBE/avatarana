const dot = document.getElementById("status-dot");
const statusText = document.getElementById("status-text");
const promptToggle = document.getElementById("prompt-toggle");
const autoDetectToggle = document.getElementById("autodetect-toggle");
const siteToggle = document.getElementById("site-toggle");
const siteHostLabel = document.getElementById("site-host-label");
const mediaSection = document.getElementById("media-section");
const mediaList = document.getElementById("media-list");
const form = document.getElementById("quick-add-form");
const urlInput = document.getElementById("url-input");
const feedback = document.getElementById("feedback");

let currentTabHost = "";

function setFeedback(msg) {
  if (!feedback) return;
  feedback.textContent = msg || "";
  feedback.hidden = !msg;
}

chrome.storage.local.get(
  { autoDetectMedia: true, promptOnDownload: true, disabledHosts: [] },
  ({ autoDetectMedia, promptOnDownload, disabledHosts }) => {
    if (promptToggle) {
      promptToggle.checked = promptOnDownload !== false;
    }
    autoDetectToggle.checked = autoDetectMedia !== false;

    chrome.tabs.query({ active: true, currentWindow: true }, (tabs) => {
      const tabUrl = tabs?.[0]?.url || "";
      try {
        currentTabHost = /^https?:/i.test(tabUrl) ? new URL(tabUrl).hostname : "";
      } catch {
        currentTabHost = "";
      }
      const list = Array.isArray(disabledHosts) ? disabledHosts : [];
      siteHostLabel.textContent = currentTabHost
        ? `Enable on ${currentTabHost}`
        : "Site capture unavailable";
      siteToggle.disabled = !currentTabHost;
      siteToggle.checked = currentTabHost ? !list.includes(currentTabHost) : false;
    });
  }
);

if (promptToggle) {
  promptToggle.addEventListener("change", () => {
    chrome.storage.local.set({ promptOnDownload: promptToggle.checked });
  });
}

autoDetectToggle.addEventListener("change", () => {
  chrome.storage.local.set({ autoDetectMedia: autoDetectToggle.checked });
});

siteToggle.addEventListener("change", () => {
  if (!currentTabHost) return;
  chrome.storage.local.get({ disabledHosts: [] }, ({ disabledHosts }) => {
    const list = new Set(Array.isArray(disabledHosts) ? disabledHosts : []);
    if (siteToggle.checked) {
      list.delete(currentTabHost);
    } else {
      list.add(currentTabHost);
    }
    chrome.storage.local.set({ disabledHosts: Array.from(list) });
  });
});

let pingSettled = false;
const pingTimeout = setTimeout(() => {
  if (pingSettled) return;
  pingSettled = true;
  dot.classList.add("disconnected");
  statusText.textContent = "Offline";
}, 4000);

chrome.runtime.sendMessage({ kind: "ping" }, (resp) => {
  if (pingSettled) return;
  pingSettled = true;
  clearTimeout(pingTimeout);
  const lastErr = chrome.runtime.lastError?.message;
  if (!lastErr && resp?.ok) {
    dot.classList.add("connected");
    statusText.textContent =
      resp.result.activeDownloads > 0
        ? `${resp.result.activeDownloads} active`
        : "Ready";
  } else {
    dot.classList.add("disconnected");
    statusText.textContent = "Offline";
    if (lastErr) setFeedback(lastErr);
  }
});

chrome.runtime.sendMessage({ kind: "get_tab_media" }, (resp) => {
  mediaList.textContent = "";
  const items = resp?.items || [];
  if (mediaSection) {
    mediaSection.hidden = items.length === 0;
  }
  if (items.length === 0) return;

  for (const item of items.slice(0, 4)) {
    const row = document.createElement("div");
    row.className = "media-item";
    const label = document.createElement("span");
    label.className = "media-title";
    label.textContent = item.title || item.url;

    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "media-btn";
    const hasFormats = Boolean(item.assetId && Array.isArray(item.formats) && item.formats.length > 0);
    const needsProbe = !hasFormats && (item.kind === "HLS" || item.kind === "DASH" || item.isBlobOnly);
    btn.textContent = item.isDrmProtected ? "DRM" : needsProbe ? "Analyze" : "Download";
    btn.disabled = Boolean(item.isDrmProtected);
    btn.addEventListener("click", () => {
      const inspectUrl = item.isBlobOnly ? item.pageUrl || resp.tabUrl : item.url;
      const chosenFormat = hasFormats ? item.formats[0] : null;
      const kind = needsProbe ? "probe_media" : "download_media";
      setFeedback(needsProbe ? "Analyzing stream…" : "Starting download…");
      chrome.runtime.sendMessage(
        {
          kind,
          assetId: item.assetId || null,
          formatId: chosenFormat?.formatId || null,
          url: needsProbe ? inspectUrl : chosenFormat?.streamUrl || (item.isBlobOnly ? item.pageUrl || resp.tabUrl : item.url),
          fileName: item.title || null,
          pageUrl: item.pageUrl || resp.tabUrl || null,
          mediaType: item.mediaType,
          mediaUrlKey: item.url,
        },
        (r) => {
          setFeedback(
            r?.ok
              ? needsProbe
                ? `Ready (${r.result.formats?.length || 1} formats)`
                : "Download started"
              : r?.error || "Failed"
          );
        }
      );
    });

    row.appendChild(label);
    row.appendChild(btn);
    mediaList.appendChild(row);
  }
});

form.addEventListener("submit", (e) => {
  e.preventDefault();
  setFeedback("Sending…");
  chrome.runtime.sendMessage(
    { kind: "send_url", url: urlInput.value.trim() },
    (resp) => {
      if (resp?.ok) {
        setFeedback("Download started");
        urlInput.value = "";
      } else {
        setFeedback(resp?.error || "Desktop app not running");
      }
    }
  );
});
