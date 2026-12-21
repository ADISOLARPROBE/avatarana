const dot = document.getElementById("status-dot");
const statusText = document.getElementById("status-text");
const promptToggle = document.getElementById("prompt-toggle");
const autoDetectToggle = document.getElementById("autodetect-toggle");
const siteToggle = document.getElementById("site-toggle");
const siteHostLabel = document.getElementById("site-host-label");
const form = document.getElementById("quick-add-form");
const urlInput = document.getElementById("url-input");
const feedback = document.getElementById("feedback");
const mediaList = document.getElementById("media-list");
const recentList = document.getElementById("recent-list");
const clearMediaBtn = document.getElementById("clear-media");
const refreshBtn = document.getElementById("refresh-btn");

let currentTabHost = "";

function formatBytes(bytes) {
  if (!bytes || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB"];
  let val = bytes;
  let i = 0;
  while (val >= 1024 && i + 1 < units.length) {
    val /= 1024;
    i++;
  }
  return i === 0 ? `${val} B` : `${val.toFixed(1)} ${units[i]}`;
}

chrome.storage.local.get(
  { autoDetectMedia: true, promptOnDownload: true, disabledHosts: [] },
  ({ autoDetectMedia, promptOnDownload, disabledHosts }) => {
    if (promptToggle) {
      promptToggle.checked = promptOnDownload !== false;
    }

    if (autoDetectToggle) {
      autoDetectToggle.checked = autoDetectMedia !== false;
    }
    chrome.tabs.query({ active: true, currentWindow: true }, (tabs) => {
      const tabUrl = tabs?.[0]?.url || "";
      try {
        currentTabHost = /^https?:/i.test(tabUrl) ? new URL(tabUrl).hostname : "";
      } catch {
        currentTabHost = "";
      }
      const list = Array.isArray(disabledHosts) ? disabledHosts : [];
      if (siteHostLabel) {
        siteHostLabel.textContent = currentTabHost || "Unavailable on browser internal page";
      }
      if (siteToggle) {
        siteToggle.disabled = !currentTabHost;
        siteToggle.checked = currentTabHost ? !list.includes(currentTabHost) : false;
      }
    });
  }
);

if (promptToggle) {
  promptToggle.addEventListener("change", () => {
    chrome.storage.local.set({ promptOnDownload: promptToggle.checked });
  });
}

if (autoDetectToggle) {
  autoDetectToggle.addEventListener("change", () => {
    chrome.storage.local.set({ autoDetectMedia: autoDetectToggle.checked });
  });
}

if (siteToggle) {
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
}

function refreshStatus() {
  let settled = false;
  const fallbackTimer = setTimeout(() => {
    if (settled) return;
    settled = true;
    dot.classList.remove("connected");
    dot.classList.add("disconnected");
    statusText.textContent = "Offline";
  }, 4000);

  chrome.runtime.sendMessage({ kind: "ping" }, (resp) => {
    if (settled) return;
    settled = true;
    clearTimeout(fallbackTimer);
    dot.classList.remove("connected", "disconnected");
    const lastErr = chrome.runtime.lastError?.message;
    if (!lastErr && resp?.ok) {
      dot.classList.add("connected");
      statusText.textContent = `Connected · ${resp.result.activeDownloads} active`;
    } else {
      dot.classList.add("disconnected");
      statusText.textContent = "Host not registered";
      const errMsg = lastErr || resp?.error;
      if (errMsg && feedback) {
        feedback.textContent = `${errMsg} (ID: ${chrome.runtime.id})`;
      }
    }
  });
}

function refreshTabMedia() {
  if (!mediaList) return;
  chrome.runtime.sendMessage({ kind: "get_tab_media" }, (resp) => {
    const items = resp?.items || [];
    mediaList.textContent = "";
    if (items.length === 0) {
      const empty = document.createElement("div");
      empty.className = "empty";
      empty.textContent = "No HLS/DASH/media streams detected on this tab.";
      mediaList.appendChild(empty);
      return;
    }

    for (const item of items) {
      const row = document.createElement("div");
      row.className = "item-row";

      const top = document.createElement("div");
      top.className = "item-top";

      const tag = document.createElement("span");
      tag.className = "tag";
      tag.textContent = item.kind;

      const name = document.createElement("span");
      name.className = "item-name";
      if (item.title) {
        name.textContent = item.title;
      } else {
        try {
          const u = new URL(item.url);
          name.textContent = u.pathname.split("/").pop() || u.host;
        } catch {
          name.textContent = item.url;
        }
      }
      name.title = item.url;

      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "mini-btn";
      const hasFormats = Boolean(item.assetId && Array.isArray(item.formats) && item.formats.length > 0);
      const isManifest = item.kind === "HLS" || item.kind === "DASH";
      const needsProbe = !hasFormats && (isManifest || item.isBlobOnly);
      btn.disabled = Boolean(item.isDrmProtected);
      btn.textContent = item.isDrmProtected
        ? "DRM"
        : needsProbe
        ? "Probe"
        : "Download";
      btn.addEventListener("click", () => {
        const inspectUrl = item.isBlobOnly ? item.pageUrl || resp.tabUrl : item.url;
        const chosenFormat = hasFormats ? item.formats[0] : null;
        const kind = needsProbe ? "probe_media" : "download_media";
        feedback.textContent = needsProbe ? "Inspecting formats…" : "Queueing in Avatarana…";
        chrome.runtime.sendMessage(
          {
            kind,
            assetId: item.assetId || null,
            formatId: chosenFormat?.formatId || null,
            url: needsProbe ? inspectUrl : chosenFormat?.streamUrl || (item.isBlobOnly ? item.pageUrl || resp.tabUrl : item.url),
            fileName: item.title || null,
            pageUrl: item.pageUrl || resp.tabUrl,
            mediaType: item.mediaType,
            mediaUrlKey: item.url,
          },
          (r) => {
            feedback.textContent = r?.ok
              ? needsProbe
                ? `Inspected: ${r.result.formats?.length || 1} format(s). Click Download now.`
                : "Queued in Avatarana."
              : r?.error || "Failed to send to Avatarana.";
            refreshTabMedia();
            refreshRecent();
          }
        );
      });

      top.appendChild(tag);
      top.appendChild(name);
      top.appendChild(btn);
      row.appendChild(top);
      mediaList.appendChild(row);
    }
  });
}

function refreshRecent() {
  if (!recentList) return;
  chrome.runtime.sendMessage({ kind: "list_recent" }, (resp) => {
    recentList.textContent = "";
    if (!resp?.ok || !Array.isArray(resp.result) || resp.result.length === 0) {
      const empty = document.createElement("div");
      empty.className = "empty";
      empty.textContent = resp?.ok
        ? "No downloads in Avatarana yet."
        : "Register native host in Avatarana → Integrations.";
      recentList.appendChild(empty);
      return;
    }

    for (const dl of resp.result.slice(0, 8)) {
      const row = document.createElement("div");
      row.className = "item-row";

      const top = document.createElement("div");
      top.className = "item-top";

      const name = document.createElement("span");
      name.className = "item-name";
      name.textContent = dl.fileName || dl.sourceUrl;

      const tag = document.createElement("span");
      tag.className = "tag";
      tag.textContent = `${dl.status} · ${formatBytes(dl.totalBytes || dl.downloadedBytes)}`;

      top.appendChild(name);
      top.appendChild(tag);

      const track = document.createElement("div");
      track.className = "bar-track";
      const fill = document.createElement("div");
      fill.className = "bar-fill";
      const pct =
        dl.totalBytes && dl.totalBytes > 0
          ? Math.min(100, (dl.downloadedBytes / dl.totalBytes) * 100)
          : dl.status === "completed"
          ? 100
          : 0;
      fill.style.width = `${pct}%`;
      track.appendChild(fill);

      row.appendChild(top);
      row.appendChild(track);
      recentList.appendChild(row);
    }
  });
}

form.addEventListener("submit", (e) => {
  e.preventDefault();
  const target = urlInput.value.trim();
  if (!target) return;
  feedback.textContent = "Sending to Avatarana…";
  chrome.runtime.sendMessage({ kind: "send_url", url: target }, (resp) => {
    if (resp?.ok) {
      feedback.textContent = `Queued (${resp.result.downloadId.slice(0, 8)})`;
      urlInput.value = "";
      refreshStatus();
      refreshRecent();
    } else {
      feedback.textContent = resp?.error || "Failed to contact native host";
    }
  });
});

if (clearMediaBtn) {
  clearMediaBtn.addEventListener("click", () => {
    chrome.runtime.sendMessage({ kind: "clear_tab_media" }, () => {
      refreshTabMedia();
    });
  });
}

if (refreshBtn) {
  refreshBtn.addEventListener("click", () => {
    refreshStatus();
    refreshTabMedia();
    refreshRecent();
  });
}

refreshStatus();
refreshTabMedia();
refreshRecent();
setInterval(() => {
  refreshStatus();
  refreshRecent();
}, 3000);
