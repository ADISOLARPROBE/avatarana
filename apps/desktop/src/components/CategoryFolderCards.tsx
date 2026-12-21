import type { Category, Download } from "../types";
import { formatBytes } from "../lib/format";

interface CategoryFolderCardsProps {
  categories: Category[];
  downloads: Download[];
  selectedCategoryId: string | null;
  onSelectCategory: (categoryId: string | null) => void;
}

const PEEK_BADGES: Record<string, string[]> = {
  documents: ["PDF", "DOC"],
  archives: ["ZIP", "7Z"],
  images: ["PNG", "JPG"],
  videos: ["MP4", "MKV"],
  music: ["MP3", "FLAC"],
  programs: ["EXE", "MSI"],
  other: ["BIN"],
};

export function CategoryFolderCards({
  categories,
  downloads,
  selectedCategoryId,
  onSelectCategory,
}: CategoryFolderCardsProps) {
  return (
    <div className="flex flex-nowrap items-stretch justify-between gap-2">
      {categories.map((cat) => {
        const items = downloads.filter((d) => d.categoryId === cat.id);
        const totalSize = items.reduce(
          (acc, item) => acc + (item.totalBytes ?? item.downloadedBytes),
          0
        );
        const isSelected = selectedCategoryId === cat.id;
        const badges =
          PEEK_BADGES[cat.slug] ??
          cat.extensions.slice(0, 2).map((e) => e.toUpperCase());

        return (
          <button
            key={cat.id}
            type="button"
            onClick={() => onSelectCategory(isSelected ? null : cat.id)}
            className={`group flex min-w-0 flex-1 flex-col items-center rounded-2xl border px-2 py-3 text-center transition ${
              isSelected
                ? "border-white/35 bg-white/[0.06] shadow-[0_0_24px_rgba(255,255,255,0.06)]"
                : "border-transparent bg-transparent hover:border-white/[0.08] hover:bg-white/[0.025]"
            }`}
          >
            {/* Sculpted matte SVG folder matching reference */}
            <div className="relative mb-2.5 flex aspect-[112/82] w-full max-w-[124px] items-center justify-center">
              <svg
                viewBox="0 0 112 82"
                className="h-full w-full drop-shadow-[0_6px_14px_rgba(0,0,0,0.45)]"
                fill="none"
              >
                {/* Back folder body with curved top-left tab */}
                <path
                  d="M10 18C10 13.5817 13.5817 10 18 10H39.5C42.1 10 44.54 11.26 46.04 13.38L49.46 18.22C50.96 20.34 53.4 21.6 56 21.6H94C98.4183 21.6 102 25.1817 102 29.6V66C102 70.4183 98.4183 74 94 74H18C13.5817 74 10 70.4183 10 66V18Z"
                  fill={isSelected ? "#2C2C33" : "#222227"}
                  stroke={isSelected ? "rgba(255,255,255,0.28)" : "rgba(255,255,255,0.09)"}
                  strokeWidth="1.2"
                />

                {/* Peeking paper cards inside folder */}
                {badges[0] && (
                  <g className=" origin-bottom transition-transform duration-200 group-hover:-translate-y-1">
                    <rect
                      x="22"
                      y="20"
                      width="36"
                      height="26"
                      rx="5"
                      transform="rotate(-5 22 20)"
                      fill="#4B4B54"
                      stroke="rgba(255,255,255,0.16)"
                      strokeWidth="0.9"
                    />
                    <text
                      x="30"
                      y="31"
                      transform="rotate(-5 22 20)"
                      fill="#E4E4E7"
                      fontSize="8.5"
                      fontWeight="700"
                      letterSpacing="0.04em"
                    >
                      {badges[0]}
                    </text>
                  </g>
                )}

                {badges[1] && (
                  <g className="origin-bottom transition-transform duration-200 group-hover:-translate-y-1">
                    <rect
                      x="48"
                      y="18"
                      width="38"
                      height="26"
                      rx="5"
                      transform="rotate(4 48 18)"
                      fill="#5A5A64"
                      stroke="rgba(255,255,255,0.18)"
                      strokeWidth="0.9"
                    />
                    <text
                      x="56"
                      y="30"
                      transform="rotate(4 48 18)"
                      fill="#F4F4F5"
                      fontSize="8.5"
                      fontWeight="700"
                      letterSpacing="0.04em"
                    >
                      {badges[1]}
                    </text>
                  </g>
                )}

                {/* Sculpted front pocket with curved dip */}
                <path
                  d="M8 38C8 34.134 11.134 31 15 31H44.5C47.4 31 50.12 29.74 52 27.55C53.88 25.36 56.6 24.1 59.5 24.1H97C100.866 24.1 104 27.234 104 31.1V66C104 70.9706 99.9706 75 95 75H17C12.0294 75 8 70.9706 8 66V38Z"
                  fill={isSelected ? "#35353E" : "#2B2B31"}
                  stroke={
                    isSelected
                      ? "rgba(255,255,255,0.45)"
                      : "rgba(255,255,255,0.11)"
                  }
                  strokeWidth="1.2"
                />
              </svg>
            </div>

            <span className="max-w-full truncate text-[13px] font-semibold text-zinc-100">
              {cat.name}
            </span>
            <span className="mt-0.5 max-w-full truncate text-[11px] text-zinc-500">
              {items.length} {items.length === 1 ? "file" : "files"}
              {totalSize > 0 ? ` · ${formatBytes(totalSize)}` : ""}
            </span>
          </button>
        );
      })}
    </div>
  );
}
