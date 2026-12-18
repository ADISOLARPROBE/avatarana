import { describe, expect, it } from "vitest";
import Coordinator from "../../../../browser-extensions/shared/media-coordinator.js";

describe("TabMediaCoordinator (background coordination + MSE correlation)", () => {
  it("filters segment chunks, deduplicates network media, and correlates MSE blob metadata", () => {
    const coord = new Coordinator.TabMediaCoordinator();

    // Segment chunks (.ts / .m4s / seg-1) must be excluded to prevent spam.
    expect(
      coord.recordNetworkMedia(7, {
        url: "https://cdn.example.com/hls/seg-001.ts",
        requestType: "xmlhttprequest",
        contentType: "video/mp2t",
      })
    ).toBe(false);

    // Master manifest is accepted once and deduplicated on repeat.
    expect(
      coord.recordNetworkMedia(7, {
        url: "https://cdn.example.com/hls/master.m3u8#frag",
        pageUrl: "https://watch.example.com/v/1",
        requestType: "xmlhttprequest",
        contentType: "application/vnd.apple.mpegurl",
      })
    ).toBe(true);
    expect(
      coord.recordNetworkMedia(7, {
        url: "https://cdn.example.com/hls/master.m3u8",
        requestType: "xmlhttprequest",
        contentType: "application/vnd.apple.mpegurl",
      })
    ).toBe(false);

    // DOM observer emits an MSE blob player snapshot with real title/poster/duration.
    coord.recordDomSnapshot(7, {
      elementKey: "dom-media-1",
      mediaType: "video",
      sourceUrl: "blob:https://watch.example.com/8b2f1c",
      pageUrl: "https://watch.example.com/v/1",
      title: "Keynote Replay 2026",
      thumbnailUrl: "https://cdn.example.com/poster.jpg",
      durationSeconds: 312,
      playbackState: "playing",
      isBlob: true,
      hasDrmKeys: false,
      mimeType: null,
    });

    const merged = coord.getMergedTabItems(7);
    expect(merged.length).toBe(1);
    expect(merged[0].url).toBe("https://cdn.example.com/hls/master.m3u8");
    expect(merged[0].kind).toBe("HLS");
    expect(merged[0].title).toBe("Keynote Replay 2026");
    expect(merged[0].thumbnailUrl).toBe("https://cdn.example.com/poster.jpg");
    expect(merged[0].durationSeconds).toBe(312);
    expect(merged[0].playbackState).toBe("playing");
    expect(merged[0].isBlobOnly).toBe(false);
  });

  it("supports simultaneous multi-element audio and video streams and attaches probe formats", () => {
    const coord = new Coordinator.TabMediaCoordinator();

    coord.recordDomSnapshot(12, {
      elementKey: "dom-1",
      mediaType: "video",
      sourceUrl: "https://cdn.example.com/intro.mp4",
      pageUrl: "https://example.com/gallery",
      title: "Intro Video",
      thumbnailUrl: null,
      durationSeconds: 45,
      playbackState: "paused",
      isBlob: false,
      hasDrmKeys: false,
      mimeType: "video/mp4",
    });

    coord.recordDomSnapshot(12, {
      elementKey: "dom-2",
      mediaType: "audio",
      sourceUrl: "https://cdn.example.com/theme.mp3",
      pageUrl: "https://example.com/gallery",
      title: "Theme Track",
      thumbnailUrl: null,
      durationSeconds: 180,
      playbackState: "playing",
      isBlob: false,
      hasDrmKeys: false,
      mimeType: "audio/mpeg",
    });

    coord.setProbeResult(12, "https://cdn.example.com/theme.mp3", {
      assetId: "asset-audio-1",
      formats: [
        {
          formatId: "direct",
          label: "theme.mp3",
          mimeType: "audio/mpeg",
          streamUrl: "https://cdn.example.com/theme.mp3",
          isAudioOnly: true,
        },
      ],
      isDrmProtected: false,
    });

    const items = coord.getMergedTabItems(12);
    expect(items.length).toBe(2);
    // Playing item appears first cleanly.
    expect(items[0].url).toBe("https://cdn.example.com/theme.mp3");
    expect(items[0].formats?.[0].isAudioOnly).toBe(true);
    expect(items[1].url).toBe("https://cdn.example.com/intro.mp4");
  });

  it("prompts Avatarana dialog strictly for brand-new in-progress downloads and blocks history replays", () => {
    const now = 1_800_000_000_000;
    const baseCtx = {
      promptOnDownload: true,
      snapshotReady: true,
      knownHistoricalIds: new Set([10, 11]),
      ownExtensionId: "ext-avatarana",
      nowMs: now,
    };

    const freshItem = {
      id: 42,
      url: "https://cdn.example.com/app-installer.exe",
      state: "in_progress",
      startTime: new Date(now - 1500).toISOString(),
    };
    expect(Coordinator.shouldPromptForDownload(freshItem, baseCtx)).toBe(true);

    // Rejects known historical IDs
    expect(
      Coordinator.shouldPromptForDownload({ ...freshItem, id: 10 }, baseCtx)
    ).toBe(false);

    // Rejects completed history states
    expect(
      Coordinator.shouldPromptForDownload({ ...freshItem, state: "complete" }, baseCtx)
    ).toBe(false);

    // Rejects old timestamps (>20s ago)
    expect(
      Coordinator.shouldPromptForDownload(
        { ...freshItem, startTime: new Date(now - 45000).toISOString() },
        baseCtx
      )
    ).toBe(false);

    // Rejects before history snapshot is ready
    expect(
      Coordinator.shouldPromptForDownload(freshItem, { ...baseCtx, snapshotReady: false })
    ).toBe(false);

    // Rejects blob URLs and own extension triggers
    expect(
      Coordinator.shouldPromptForDownload(
        { ...freshItem, url: "blob:https://example.com/123" },
        baseCtx
      )
    ).toBe(false);
    expect(
      Coordinator.shouldPromptForDownload(
        { ...freshItem, byExtensionId: "ext-avatarana" },
        baseCtx
      )
    ).toBe(false);
  });
});
