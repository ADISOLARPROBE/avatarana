declare module "*media-coordinator.js" {
  export function isValidHttpUrl(raw: unknown): boolean;
  export function shouldPromptForDownload(
    item: {
      id: number;
      url?: string;
      finalUrl?: string;
      state?: string;
      startTime?: string;
      byExtensionId?: string;
    },
    ctx: {
      promptOnDownload: boolean;
      snapshotReady: boolean;
      knownHistoricalIds?: Set<number>;
      ownExtensionId?: string;
      nowMs?: number;
    }
  ): boolean;
  export function normalizeMediaUrl(raw: string): string;
  export function classifyMediaKind(url: string, contentType?: string | null): string;
  export function isAudioResource(url: string, contentType?: string | null): boolean;
  export function isSegmentChunkUrl(url: string, contentType?: string | null): boolean;
  export function isDetectableMediaRequest(details: {
    url?: string;
    type?: string;
    contentType?: string | null;
  }): boolean;

  export class TabMediaCoordinator {
    clearTab(tabId: number): void;
    setProbeResult(tabId: number, url: string, probeData: Record<string, unknown>): void;
    recordNetworkMedia(
      tabId: number,
      entry: {
        url?: string;
        pageUrl?: string | null;
        requestType?: string;
        contentType?: string | null;
      }
    ): boolean;
    recordDomSnapshot(tabId: number, snap: Record<string, unknown>): boolean;
    removeDomElement(tabId: number, elementKey: string): boolean;
    getMergedTabItems(tabId: number): Array<{
      id: string;
      url: string;
      kind: string;
      mediaType: "video" | "audio";
      title: string;
      pageUrl: string;
      thumbnailUrl: string | null;
      durationSeconds: number | null;
      playbackState: string;
      mimeType: string | null;
      isBlobOnly: boolean;
      isDrmProtected: boolean;
      formats?: Array<{ isAudioOnly?: boolean }>;
    }>;
  }
}
