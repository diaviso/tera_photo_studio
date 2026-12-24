/** Icônes de l'application, dessinées pour elle. Toujours accompagnées d'un texte. */

const PATHS = {
  library: "M4 5h7v6H4zM13 5h7v9h-7zM4 13h7v6H4zM13 16h7v3h-7z",
  studio: "M4 14h6v6H4zM10 10V4h10v10h-6M10 10h4v4",
  jobs: "M4 6h16M4 12h10M4 18h6M17 14v6M14 17h6",
  settings: "M4 7h9M17 7h3M15 5v4M4 17h3M11 17h9M9 15v4",
  import: "M12 4v11M7.5 10.5L12 15l4.5-4.5M4 16v3a1 1 0 0 0 1 1h14a1 1 0 0 0 1-1v-3",
  upscale: "M4 14h6v6H4zM13 4h7v7M20 4l-8 8",
  export: "M12 15V4M7.5 8.5L12 4l4.5 4.5M4 14v5a1 1 0 0 0 1 1h14a1 1 0 0 0 1-1v-5",
  info: "M12 11v5M12 8v.5M12 3.5a8.5 8.5 0 1 0 0 17a8.5 8.5 0 0 0 0-17z",
  folder: "M4 7a1 1 0 0 1 1-1h4l2 2h8a1 1 0 0 1 1 1v8a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1z",
  shield: "M12 4l7 2.5V12c0 4-3 6.7-7 8-4-1.3-7-4-7-8V6.5zM9 12l2.2 2.2L15.5 10",
  warning: "M12 5l8 14H4zM12 11v3M12 16.5v.5",
  check: "M5 12.5l4.5 4.5L19 7.5",
  close: "M6 6l12 12M18 6L6 18",
  plus: "M12 6v12M6 12h12",
  minus: "M6 12h12",
  fit: "M4 9V5h4M20 9V5h-4M4 15v4h4M20 15v4h-4",
  before: "M14.5 6l-6 6 6 6",
  after: "M9.5 6l6 6-6 6",
  offline: "M5 5h14v10H5zM9 19h6M12 15v4M9.5 10l2 2 3.5-3.5",
  pointer: "M6 4l12 7-5 1.5L10.5 18z",
  tilesSmall:
    "M5 5h3v3H5zM10.5 5h3v3h-3zM16 5h3v3h-3zM5 10.5h3v3H5zM10.5 10.5h3v3h-3zM16 10.5h3v3h-3zM5 16h3v3H5zM10.5 16h3v3h-3zM16 16h3v3h-3z",
  tilesMedium: "M5 5h6v6H5zM13 5h6v6h-6zM5 13h6v6H5zM13 13h6v6h-6z",
  tilesLarge: "M5 5h14v14H5z",
  original: "M5 6h14v12H5z",
  split: "M5 6h14v12H5zM12 4v16",
  side: "M4 6h7v12H4zM13 6h7v12h-7z",
  result: "M5 6h14v12H5zM8 12.5l2.5 2.5L16 9.5",
} as const;

export type IconName = keyof typeof PATHS;

export function Icon({ name }: { name: IconName }) {
  return (
    <svg className="icon" viewBox="0 0 24 24" aria-hidden="true">
      <path d={PATHS[name]} />
    </svg>
  );
}

/** Trois carrés qui grandissent : l'emblème de l'application. */
export function Logo() {
  return (
    <svg className="logo" viewBox="0 0 48 48" aria-hidden="true">
      <defs>
        <linearGradient id="spectre" x1="0" y1="1" x2="1" y2="0">
          <stop offset="0" stopColor="var(--import)" />
          <stop offset="0.5" stopColor="var(--upscale)" />
          <stop offset="1" stopColor="var(--export)" />
        </linearGradient>
      </defs>
      <rect x="5" y="33" width="10" height="10" rx="2.5" />
      <rect x="15.5" y="19" width="13.5" height="13.5" rx="3" />
      <rect x="25" y="4" width="18" height="18" rx="4" />
    </svg>
  );
}
