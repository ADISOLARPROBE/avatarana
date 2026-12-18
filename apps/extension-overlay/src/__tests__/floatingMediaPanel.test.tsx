import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { FloatingPanel } from "../FloatingPanel";
import { observeDocumentMedia } from "../mediaDetector";
import type { DetectedDomMedia, DetectedMediaItem } from "../types";

describe("observeDocumentMedia", () => {
  it("detects video and audio elements, extracts metadata, deduplicates events, and tracks playback changes", () => {
    document.title = "Test Watch Page";
    document.body.innerHTML = "";

    const snapshots: DetectedDomMedia[] = [];
    const handle = observeDocumentMedia(document, (snap) => {
      snapshots.push(snap);
    });

    const video = document.createElement("video");
    video.setAttribute("src", "https://cdn.example.com/movie.mp4");
    video.setAttribute("poster", "https://cdn.example.com/poster.jpg");
    video.setAttribute("aria-label", "Documentary Sample");
    Object.defineProperty(video, "duration", { value: 125.4, configurable: true });
    Object.defineProperty(video, "paused", { value: false, configurable: true });
    Object.defineProperty(video, "ended", { value: false, configurable: true });

    const audio = document.createElement("audio");
    audio.setAttribute("src", "https://cdn.example.com/podcast.mp3");
    Object.defineProperty(audio, "paused", { value: true, configurable: true });
    Object.defineProperty(audio, "currentTime", { value: 0, configurable: true });

    document.body.appendChild(video);
    document.body.appendChild(audio);
    handle.rescan();

    // Emitting identical loadedmetadata twice must deduplicate.
    video.dispatchEvent(new Event("loadedmetadata"));
    video.dispatchEvent(new Event("loadedmetadata"));

    const videoSnaps = snapshots.filter((s) => s.sourceUrl.includes("movie.mp4"));
    const audioSnaps = snapshots.filter((s) => s.sourceUrl.includes("podcast.mp3"));

    expect(videoSnaps.length).toBe(1);
    expect(videoSnaps[0].title).toBe("Documentary Sample");
    expect(videoSnaps[0].thumbnailUrl).toBe("https://cdn.example.com/poster.jpg");
    expect(videoSnaps[0].durationSeconds).toBeCloseTo(125.4);
    expect(videoSnaps[0].playbackState).toBe("playing");
    expect(audioSnaps.length).toBe(1);
    expect(audioSnaps[0].mediaType).toBe("audio");

    // Transition playback state to paused
    Object.defineProperty(video, "paused", { value: true, configurable: true });
    Object.defineProperty(video, "currentTime", { value: 14, configurable: true });
    video.dispatchEvent(new Event("pause"));

    const updatedVideoSnaps = snapshots.filter((s) => s.sourceUrl.includes("movie.mp4"));
    expect(updatedVideoSnaps.length).toBe(2);
    expect(updatedVideoSnaps[1].playbackState).toBe("paused");

    // Unsafe javascript: poster URLs must be rejected
    const badVideo = document.createElement("video");
    badVideo.setAttribute("src", "https://cdn.example.com/clip.mp4");
    badVideo.setAttribute("poster", "javascript:alert(1)");
    document.body.appendChild(badVideo);
    handle.rescan();

    const clipSnap = snapshots.find((s) => s.sourceUrl.includes("clip.mp4"));
    expect(clipSnap?.thumbnailUrl).toBeNull();

    handle.disconnect();
  });
});

describe("FloatingPanel", () => {
  const sampleItems: DetectedMediaItem[] = [
    {
      id: "v-1",
      url: "https://cdn.example.com/live/master.m3u8",
      kind: "HLS",
      mediaType: "video",
      title: "Avatarana Demo Stream",
      pageUrl: "https://media.example.com/watch",
      thumbnailUrl: "https://cdn.example.com/thumb.jpg",
      durationSeconds: 185,
      playbackState: "playing",
      mimeType: "application/vnd.apple.mpegurl",
      isBlobOnly: false,
      isDrmProtected: false,
      detectedAt: 1000,
      assetId: "11111111-1111-1111-1111-111111111111",
      formats: [
        {
          formatId: "hls-0",
          label: "1920x1080 (4200 kbps)",
          resolution: "1920x1080",
          bandwidthBps: 4200000,
          streamUrl: "https://cdn.example.com/live/1080p.m3u8",
          isAudioOnly: false,
        },
        {
          formatId: "hls-audio-0",
          label: "Audio Only (English · en)",
          mimeType: "audio/mp4",
          streamUrl: "https://cdn.example.com/live/audio_en.m3u8",
          isAudioOnly: true,
        },
      ],
    },
    {
      id: "a-2",
      url: "https://cdn.example.com/bg-track.mp3",
      kind: "MP3",
      mediaType: "audio",
      title: "Background Track",
      pageUrl: "https://media.example.com/watch",
      thumbnailUrl: null,
      durationSeconds: 90,
      playbackState: "paused",
      mimeType: "audio/mpeg",
      isBlobOnly: false,
      isDrmProtected: true,
      detectedAt: 900,
      formats: [],
    },
  ];

  it("renders multi-media tabs, supports audio-only toggle, downloads selected format, and handles dismiss/disable", () => {
    const onProbeFormats = vi.fn();
    const onDownload = vi.fn();
    const onDismiss = vi.fn();
    const onDisableSite = vi.fn();

    render(
      <FloatingPanel
        hostname="media.example.com"
        items={sampleItems}
        downloadsByUrl={{
          "https://cdn.example.com/live/master.m3u8": {
            downloadId: "dl-1",
            mediaUrl: "https://cdn.example.com/live/master.m3u8",
            fileName: "Avatarana Demo Stream.ts",
            status: "downloading",
            downloadedBytes: 512 * 1024,
            totalBytes: 1024 * 1024,
            speedBps: 256 * 1024,
            etaSeconds: 2,
          },
        }}
        initialExpanded={true}
        onProbeFormats={onProbeFormats}
        onDownload={onDownload}
        onDismiss={onDismiss}
        onDisableSite={onDisableSite}
      />
    );

    expect(screen.getByText("Avatarana Demo Stream")).toBeTruthy();
    expect(screen.getByText("512.0 KB / 1.0 MB (50%)")).toBeTruthy();

    // Toggle Audio Only mode and verify format switches cleanly
    const audioBtn = screen.getByRole("button", { name: /audio/i });
    fireEvent.click(audioBtn);

    const downloadBtn = screen.getByRole("button", { name: /download audio only/i });
    fireEvent.click(downloadBtn);
    expect(onDownload).toHaveBeenCalledTimes(1);
    expect(onDownload.mock.calls[0][1]?.formatId).toBe("hls-audio-0");
    expect(onDownload.mock.calls[0][2]).toBe(true);

    // Switch to DRM-protected second tab -> Download must be disabled with DRM banner
    const secondTab = screen.getByRole("tab", { name: /#2 MP3/i });
    fireEvent.click(secondTab);
    expect(screen.getByRole("alert").textContent).toContain("DRM");
    const disabledDownload = screen.getByRole("button", { name: /download/i });
    expect((disabledDownload as HTMLButtonElement).disabled).toBe(true);

    // Site disable & dismiss buttons invoke callbacks
    fireEvent.click(screen.getByRole("button", { name: /disable on this site/i }));
    expect(onDisableSite).toHaveBeenCalledWith("media.example.com");

    fireEvent.click(screen.getByRole("button", { name: /dismiss panel/i }));
    expect(onDismiss).toHaveBeenCalledTimes(1);
  });

  it("stays collapsed as a manual popup button by default and never auto-downloads or probes until clicked", () => {
    const onProbeFormats = vi.fn();
    const onDownload = vi.fn();

    const unprobedItem: DetectedMediaItem = {
      ...sampleItems[0],
      assetId: null,
      formats: undefined,
    };

    render(
      <FloatingPanel
        hostname="media.example.com"
        items={[unprobedItem]}
        downloadsByUrl={{}}
        onProbeFormats={onProbeFormats}
        onDownload={onDownload}
        onDismiss={vi.fn()}
        onDisableSite={vi.fn()}
      />
    );

    const pillBtn = screen.getByRole("button", { name: /open avatarana download panel/i });
    expect(pillBtn).toBeTruthy();
    expect(onProbeFormats).not.toHaveBeenCalled();
    expect(onDownload).not.toHaveBeenCalled();

    fireEvent.click(pillBtn);
    expect(onProbeFormats).toHaveBeenCalledTimes(1);
    expect(onDownload).not.toHaveBeenCalled();
  });

  it("supports probing MSE/YouTube page URLs and selecting HD MP4 vs Audio Only once probed", () => {
    const onProbeFormats = vi.fn();
    const onDownload = vi.fn();
    const ytUnprobed: DetectedMediaItem = {
      id: "blob:https://www.youtube.com/watch?v=dQw4w9WgXcQ",
      url: "blob:https://www.youtube.com/abc-123",
      kind: "MSE",
      mediaType: "video",
      title: "Sample YouTube Video",
      pageUrl: "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
      thumbnailUrl: null,
      durationSeconds: 212,
      playbackState: "playing",
      mimeType: null,
      isBlobOnly: true,
      isDrmProtected: false,
      detectedAt: 2000,
    };

    const { rerender } = render(
      <FloatingPanel
        hostname="www.youtube.com"
        items={[ytUnprobed]}
        downloadsByUrl={{}}
        onProbeFormats={onProbeFormats}
        onDownload={onDownload}
        onDismiss={vi.fn()}
        onDisableSite={vi.fn()}
      />
    );

    fireEvent.click(screen.getByRole("button", { name: /open avatarana download panel/i }));
    expect(onProbeFormats).toHaveBeenCalledTimes(1);

    // Rerender with probed formats returned from yt-dlp adapter
    const ytProbed: DetectedMediaItem = {
      ...ytUnprobed,
      assetId: "22222222-2222-2222-2222-222222222222",
      formats: [
        {
          formatId: "ytdlp-video:1080",
          label: "1080p Full HD (MP4)",
          mimeType: "video/mp4",
          resolution: "1080p",
          streamUrl: "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
          isAudioOnly: false,
        },
        {
          formatId: "ytdlp-audio:mp3",
          label: "Audio Only (MP3)",
          mimeType: "audio/mpeg",
          streamUrl: "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
          isAudioOnly: true,
        },
      ],
    };
    rerender(
      <FloatingPanel
        hostname="www.youtube.com"
        items={[ytProbed]}
        downloadsByUrl={{}}
        initialExpanded={true}
        onProbeFormats={onProbeFormats}
        onDownload={onDownload}
        onDismiss={vi.fn()}
        onDisableSite={vi.fn()}
      />
    );

    const dlBtn = screen.getByRole("button", { name: /download via avatarana/i });
    expect((dlBtn as HTMLButtonElement).disabled).toBe(false);
    fireEvent.click(dlBtn);
    expect(onDownload.mock.calls[0][1]?.formatId).toBe("ytdlp-video:1080");
  });
});
