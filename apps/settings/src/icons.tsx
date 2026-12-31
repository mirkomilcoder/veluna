/**
 * Sidebar icons in the style of macOS System Settings: a white glyph on a
 * rounded tile. All tiles are of the same glass, as the Dock's are: a colour
 * for each would say nothing and tire the eye. Static markup, so it lives outside
 * the components that use it.
 */

import type { ReactNode } from "react";

export type SectionId = "home" | "appearance" | "dock" | "windows" | "menubar" | "island" | "care" | "ai" | "buddy" | "search" | "system";

export const VELUNA_MARK = <>
  <path opacity=".86" d="M756 377C850 285 930 190 1000 122C1060 65 1120 36 1195 36C1270 36 1330 60 1392 94C1310 130 1250 230 1180 312C1120 385 1040 438 945 438C870 438 810 405 756 377z" />
  <path opacity=".45" d="M700 312C740 372 830 438 945 438C1040 438 1120 385 1180 312C1145 370 1110 415 1075 455C1030 505 980 533 920 533C800 533 760 410 700 312z" />
  <path d="M32 36C153 36 274 36 395 36C480 36 535 75 575 135C620 200 660 255 700 312C760 410 800 533 920 533C980 533 1030 505 1075 455C1010 535 960 605 890 652C850 685 800 708 745 708C660 708 600 675 550 620C470 530 420 455 375 395C330 335 290 285 250 235C180 130 130 70 32 36z" />
</>;

const GLYPHS: Record<SectionId, ReactNode> = {
  // Veluna's mark.
  home: (
    <g fill="#fff" transform="translate(12 12) scale(.0098) translate(-712 -372)">{VELUNA_MARK}</g>
  ),
  // A circle half light, half dark, as macOS draws Appearance.
  appearance: (
    <>
      <circle cx="12" cy="12" r="6.6" fill="none" stroke="#fff" strokeWidth="1.6" />
      <path d="M12 5.4a6.6 6.6 0 0 1 0 13.2z" fill="#fff" />
    </>
  ),
  // A dock: three icons on a shelf.
  dock: (
    <>
      <rect x="4" y="14.5" width="16" height="5" rx="1.6" fill="#fff" opacity="0.55" />
      <rect x="6" y="10.5" width="3.4" height="3.4" rx="0.9" fill="#fff" />
      <rect x="10.3" y="10.5" width="3.4" height="3.4" rx="0.9" fill="#fff" />
      <rect x="14.6" y="10.5" width="3.4" height="3.4" rx="0.9" fill="#fff" />
    </>
  ),
  // Two overlapping windows.
  windows: (
    <>
      <rect x="4.5" y="5.5" width="11" height="8.5" rx="1.4" fill="#fff" opacity="0.55" />
      <rect x="8.5" y="9.5" width="11" height="9" rx="1.4" fill="#fff" />
      <rect x="8.5" y="9.5" width="11" height="2.2" rx="1" fill="#000" opacity="0.18" />
    </>
  ),
  // A bar across the top of a screen.
  menubar: (
    <>
      <rect x="4" y="5" width="16" height="14" rx="2" fill="#fff" opacity="0.55" />
      <rect x="4" y="5" width="16" height="3.6" rx="1.6" fill="#fff" />
      <circle cx="16.8" cy="6.8" r="0.9" fill="#46567c" />
    </>
  ),
  // The notch hanging from the top edge of a screen.
  island: (
    <>
      <rect x="4" y="5" width="16" height="14" rx="2" fill="#fff" opacity="0.55" />
      <path d="M7 5h10v1.6a3 3 0 0 1-3 3h-4a3 3 0 0 1-3-3z" fill="#fff" />
    </>
  ),
  // A spark of thought, and a smaller one.
  ai: (
    <>
      <path d="M10.500 5.200c.7 4 1.900 5.200 5.900 5.900-4 .7-5.200 1.900-5.900 5.900-.7-4-1.900-5.200-5.900-5.900 4-.7 5.200-1.900 5.900-5.900z" fill="#fff" />
      <path d="M17.300 14.400c.3 1.800.9 2.400 2.700 2.700-1.800.3-2.400.9-2.700 2.700-.3-1.800-.9-2.400-2.700-2.700 1.800-.3 2.400-.9 2.700-2.700z" fill="#fff" opacity="0.6" />
    </>
  ),
  // A shield with a heart in it.
  care: (
    <>
      <path d="M12 3.800 18.600 6v5.200c0 4.200-2.700 7.300-6.600 9-3.900-1.700-6.600-4.800-6.600-9V6z" fill="#fff" opacity="0.55" />
      <path d="M12 15.900c-2.200-1.500-3.700-2.900-3.700-4.700a2 2 0 0 1 3.700-1.100 2 2 0 0 1 3.700 1.100c0 1.800-1.500 3.200-3.700 4.700z" fill="#fff" />
    </>
  ),
  // The square robot itself.
  buddy: (
    <>
      <path d="M5.5 6h13v3H20v2.6h-1.5V18H17v-3.4h-1.300V18h-1.500v-3.400H9.800V18H8.300v-3.400H7V18H5.500v-6.400H4V9h1.500z" fill="#fff" />
      <path d="M7.700 8.400h1.500V11H7.700zM14.800 8.400h1.500V11h-1.500z" fill="#46567c" />
    </>
  ),
  // A magnifying glass.
  search: (
    <g fill="none" stroke="#fff" strokeWidth="2" strokeLinecap="round">
      <circle cx="10.5" cy="10.5" r="4.8" />
      <path d="m14.2 14.2 4.3 4.3" />
    </g>
  ),
  // A gear.
  system: (
    <path
      fill="#fff"
      d="M924.8 626.1l-65.4-55.9c3.1-19 4.7-38.4 4.7-57.7s-1.6-38.8-4.7-57.7l65.4-55.9a32.03 32.03 0 0 0 9.3-35.2l-.9-2.6a442.5 442.5 0 0 0-79.6-137.7l-1.8-2.1a32.12 32.12 0 0 0-35.1-9.5l-81.2 28.9c-30-24.6-63.4-44-99.6-57.5l-15.7-84.9a32.05 32.05 0 0 0-25.8-25.7l-2.7-.5c-52-9.4-106.8-9.4-158.8 0l-2.7.5a32.05 32.05 0 0 0-25.8 25.7l-15.8 85.3a353.4 353.4 0 0 0-98.9 57.3l-81.8-29.1a32 32 0 0 0-35.1 9.5l-1.8 2.1a445.9 445.9 0 0 0-79.6 137.7l-.9 2.6c-4.5 12.5-.8 26.5 9.3 35.2l66.2 56.5c-3.1 18.8-4.6 38-4.6 57c0 19.2 1.5 38.4 4.6 57l-66 56.5a32.03 32.03 0 0 0-9.3 35.2l.9 2.6c18.1 50.3 44.8 96.8 79.6 137.7l1.8 2.1a32.12 32.12 0 0 0 35.1 9.5l81.8-29.1c29.8 24.5 63 43.9 98.9 57.3l15.8 85.3a32.05 32.05 0 0 0 25.8 25.7l2.7.5a448.3 448.3 0 0 0 158.8 0l2.7-.5a32.05 32.05 0 0 0 25.8-25.7l15.7-84.9c36.2-13.6 69.6-32.9 99.6-57.5l81.2 28.9a32 32 0 0 0 35.1-9.5l1.8-2.1c34.8-41.1 61.5-87.4 79.6-137.7l.9-2.6c4.3-12.4.6-26.3-9.5-35m-412.3 52.2c-97.1 0-175.8-78.7-175.8-175.8s78.7-175.8 175.8-175.8s175.8 78.7 175.8 175.8s-78.7 175.8-175.8 175.8"
      transform="translate(1.8 1.8) scale(0.01953125)"
    />
  ),
};

export function SectionIcon({ section, size = 22 }: { section: SectionId; size?: number }) {
  const gradient = `tile-${section}-${size}`;
  return (
    <svg className="nav-icon" viewBox="0 0 24 24" width={size} height={size} aria-hidden="true">
      <defs>
        <linearGradient id={gradient} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" style={{ stopColor: "var(--tile-top)" }} />
          <stop offset="1" style={{ stopColor: "var(--tile-bottom)" }} />
        </linearGradient>
      </defs>
      <rect width="24" height="24" rx="6.5" fill={`url(#${gradient})`} />
      <rect x=".5" y=".5" width="23" height="23" rx="6" fill="none" stroke="#fff" strokeOpacity=".3" />
      {GLYPHS[section]}
    </svg>
  );
}
