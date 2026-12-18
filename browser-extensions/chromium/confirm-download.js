const params = new URLSearchParams(window.location.search);
const itemId = Number(params.get("id"));

try {
  const w = window.outerWidth || 480;
  const h = window.outerHeight || 370;
  const availLeft = typeof window.screen.availLeft === "number" ? window.screen.availLeft : 0;
  const availTop = typeof window.screen.availTop === "number" ? window.screen.availTop : 0;
  const left = Math.round(availLeft + (window.screen.availWidth - w) / 2);
  const top = Math.round(availTop + (window.screen.availHeight - h) / 2);
  window.moveTo(left, top);
} catch {
  // Ignore if browser blocks repositioning.
}

const hostBadge = document.getElementById("host-badge");
const urlBox = document.getElementById("url-box");
const filenameInput = document.getElementById("filename-input");
const sizeText = document.getElementById("size-text");
const mimeText = document.getElementById("mime-text");
const errBox = document.getElementById("err-box");
const cancelBtn = document.getElementById("cancel-btn");
const browserBtn = document.getElementById("browser-btn");
const startBtn = document.getElementById("start-btn");

function formatBytes(bytes) {
  if (!bytes || bytes <= 0) return "Unknown";
  const units = ["B", "KB", "MB", "GB"];
  let val = bytes;
  let i = 0;
  while (val >= 1024 && i + 1 < units.length) {
    val /= 1024;
    i += 1;
  }
  return i === 0 ? `${Math.round(val)} B` : `${val.toFixed(1)} ${units[i]}`;
}

function showError(msg) {
  errBox.style.display = "block";
  errBox.textContent = msg;
}

function setBusy(busy) {
  cancelBtn.disabled = busy;
  browserBtn.disabled = busy;
  startBtn.disabled = busy;
}

let filenameEditedByUser = false;
filenameInput.addEventListener("input", () => {
  filenameEditedByUser = true;
});

function applyPendingItem(item) {
  urlBox.textContent = item.url;
  urlBox.title = item.url;
  if (!filenameEditedByUser && item.fileName) {
    filenameInput.value = item.fileName;
  }
  sizeText.textContent = formatBytes(item.fileSize);
  mimeText.textContent = item.mime || "Application / File";
  try {
    hostBadge.textContent = new URL(item.url).hostname || "File Download";
  } catch {
    hostBadge.textContent = "File Download";
  }
}

if (!Number.isFinite(itemId)) {
  showError("Missing pending download identifier.");
  setBusy(true);
} else {
  chrome.runtime.sendMessage({ kind: "get_pending_download", id: itemId }, (resp) => {
    if (!resp?.ok || !resp.item) {
      showError("Download session expired or already handled.");
      startBtn.disabled = true;
      return;
    }
    applyPendingItem(resp.item);
  });

  chrome.runtime.onMessage.addListener((msg) => {
    if (msg?.kind === "pending_download_updated" && msg.item?.id === itemId) {
      applyPendingItem(msg.item);
    }
  });
}

startBtn.addEventListener("click", () => {
  setBusy(true);
  errBox.style.display = "none";
  chrome.runtime.sendMessage(
    {
      kind: "confirm_browser_download",
      id: itemId,
      fileName: filenameInput.value.trim() || null,
    },
    (resp) => {
      if (resp?.ok) {
        window.close();
      } else {
        setBusy(false);
        showError(resp?.error || "Avatarana could not accept this download. Use Download in Browser.");
      }
    }
  );
});

browserBtn.addEventListener("click", () => {
  setBusy(true);
  chrome.runtime.sendMessage({ kind: "fallback_browser_download", id: itemId }, () => {
    window.close();
  });
});

cancelBtn.addEventListener("click", () => {
  setBusy(true);
  chrome.runtime.sendMessage({ kind: "cancel_browser_download", id: itemId }, () => {
    window.close();
  });
});
