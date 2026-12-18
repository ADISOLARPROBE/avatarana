import React, { Suspense, lazy } from "react";
import ReactDOM from "react-dom/client";
import { MiniDownloadWindow } from "./components/MiniDownloadWindow";
import "./index.css";

const App = lazy(() =>
  import("./App").then((mod) => ({ default: mod.App }))
);

const search = new URLSearchParams(window.location.search);
const miniDownloadId = search.get("miniDownload");
const miniPromptId = search.get("miniPrompt");

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    {miniDownloadId || miniPromptId ? (
      <MiniDownloadWindow
        downloadId={miniDownloadId ?? undefined}
        promptId={miniPromptId ?? undefined}
      />
    ) : (
      <Suspense
        fallback={
          <div className="flex h-screen items-center justify-center bg-[#08080A] text-xs text-zinc-400">
            Loading Avatarana…
          </div>
        }
      >
        <App />
      </Suspense>
    )}
  </React.StrictMode>
);
