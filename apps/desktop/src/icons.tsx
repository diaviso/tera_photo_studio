/** Icônes de l'application, dessinées pour elle. Toujours accompagnées d'un texte. */

const PATHS = {
  library: "M4 5h7v6H4zM13 5h7v9h-7zM4 13h7v6H4zM13 16h7v3h-7z",
  studio: "M4 14h6v6H4zM10 10V4h10v10h-6M10 10h4v4",
  flows: "M9 4h6v4H9zM4 16h6v4H4zM14 16h6v4h-6zM12 8v4M7 16v-4h10v4",
  jobs: "M4 6h16M4 12h10M4 18h6M17 14v6M14 17h6",
  settings: "M4 7h9M17 7h3M15 5v4M4 17h3M11 17h9M9 15v4",
  import: "M12 4v11M7.5 10.5L12 15l4.5-4.5M4 16v3a1 1 0 0 0 1 1h14a1 1 0 0 0 1-1v-3",
  upscale: "M4 14h6v6H4zM13 4h7v7M20 4l-8 8",
  sheet: "M4 4h16v16H4zM7 7h4v4H7zM13 7h4v4h-4zM7 13h4v4H7zM13 13h4v4h-4z",
  remote:
    "M7 18a4 4 0 0 1-.5-7.970A5.500 5.500 0 0 1 17 9a4.500 4.500 0 0 1 0 9M12 19v-7M9 14.500l3-3 3 3",
  benchmark: "M5 18a8.500 8.500 0 1 1 14 0M12 13.500l4-4.500M12 12.500v2",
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
  help: "M12 3.5a8.5 8.5 0 1 0 0 17a8.5 8.5 0 0 0 0-17zM9.5 10a2.5 2.5 0 1 1 3.4 2.3c-.6.3-.9.7-.9 1.4M12 16.5v.3",
  search: "M10.5 4.5a6 6 0 1 0 0 12a6 6 0 0 0 0-12zM15 15l5 5",
  star: "M12 4l2.5 5.2 5.5.7-4 3.9 1 5.7-5-2.8-5 2.8 1-5.7-4-3.9 5.5-.7z",
  picked: "M12 3.5a8.5 8.5 0 1 0 0 17a8.5 8.5 0 0 0 0-17zM8.5 12.3l2.5 2.5 4.5-5",
  rejected: "M12 3.5a8.5 8.5 0 1 0 0 17a8.5 8.5 0 0 0 0-17zM9.2 9.2l5.6 5.6M14.8 9.2l-5.6 5.6",
  unmarked: "M12 3.5a8.5 8.5 0 1 0 0 17a8.5 8.5 0 0 0 0-17zM9 12h6",
  tag: "M4 5h7l9 9-6 6-9-9zM8 8.8v.4",
  album: "M7 4h13v11H7zM4 8v11h13M10 12l2.5-3 2 2 1.5-1.5 2 2.5",
  smart:
    "M12 4l1.6 4.4L18 10l-4.4 1.6L12 16l-1.6-4.4L6 10l4.4-1.6zM18 15l.8 2.2L21 18l-2.2.8L18 21l-.8-2.2L15 18l2.2-.8z",
  project: "M4 8h16v11H4zM9 8V5h6v3M4 12.5h16",
  clock: "M12 3.5a8.5 8.5 0 1 0 0 17a8.5 8.5 0 0 0 0-17zM12 7.5V12l3 2",
  trash: "M5 7h14M9 7V4.5h6V7M7 7l1 12.5h8L17 7M10.5 10.5v6M13.5 10.5v6",
  sky: "M4 18h16M6.5 18a3.5 3.5 0 0 1 .4-7 5.5 5.5 0 0 1 10.5 1.4A3 3 0 0 1 17.5 18",
  heal: "M8.2 15.8L15.8 8.2M5.5 13.2l7.7-7.7a3.75 3.75 0 0 1 5.3 5.3l-7.7 7.7a3.75 3.75 0 0 1-5.3-5.3zM10.2 10.2h.01M13.8 13.8h.01M12 12h.01",
  target: "M12 3v4M12 17v4M3 12h4M17 12h4M12 6.5a5.5 5.5 0 1 1 0 11 5.5 5.5 0 0 1 0-11z",
  copy: "M9 9h10v10H9zM5 15V5h10",
  undo: "M9 6L4.5 10.5 9 15M4.5 10.5H14a5 5 0 0 1 0 10h-3",
  list: "M4 6h3v3H4zM10 7.5h10M4 13h3v3H4zM10 14.5h10",
  more: "M6 12v.1M12 12v.1M18 12v.1",
  open: "M9.5 6l6 6-6 6",
  edit: "M5 19l1-4L16 5l3 3L9 18z",
  filter: "M4 5h16l-6 7.5V19l-4-2v-4.5z",
  up: "M12 19V5M6.5 10.5L12 5l5.5 5.5",
  down: "M12 5v14M6.5 13.5L12 19l5.5-5.5",
  blurry:
    "M12 4c3.5 4 5.5 6.7 5.5 9.5a5.5 5.5 0 0 1-11 0C6.5 10.7 8.5 8 12 4zM9.5 14a2.5 2.5 0 0 0 2.5 2.5",
  dark: "M19 14.5A8 8 0 0 1 9.5 5a8 8 0 1 0 9.5 9.5z",
  bright:
    "M12 8a4 4 0 1 0 0 8a4 4 0 0 0 0-8zM12 3v2M12 19v2M3 12h2M19 12h2M5.6 5.6L7 7M17 17l1.4 1.4M5.6 18.4L7 17M17 7l1.4-1.4",
  copies: "M8 8h11v11H8zM5 16V5h11",
  similar: "M4 7h9v10H4zM16 8.5h4v7h-4",
  series: "M4 6h7v12H4zM14 6.5v11M17 7.5v9M20 8.5v7",
  analyze: "M10.5 4.5a6 6 0 1 0 0 12a6 6 0 0 0 0-12zM15 15l5 5M8 11l2-2.5 1.5 1.5L13 8.5",
  relink:
    "M10 14l4-4M11 7l1.5-1.5a3.9 3.9 0 0 1 5.5 5.5L16.5 12.5M13 17l-1.5 1.5a3.9 3.9 0 0 1-5.5-5.5L7.5 11.5",
  display: "M4 5h16v11H4zM9 20h6M12 16v4",
  storage: "M5 6c0-3 14-3 14 0v12c0 3-14 3-14 0zM5 6c0 3 14 3 14 0M5 12c0 3 14 3 14 0",
  backup: "M12 3.5a8.5 8.5 0 1 1-7.8 5.2M4 4.5V9h4.5M12 8v4.5l3 1.5",
  keyboard: "M3.5 7h17v10h-17zM7 10.5v.1M10.3 10.5v.1M13.7 10.5v.1M17 10.5v.1M8 14h8",
  reset: "M5 12a7 7 0 1 1 2 5M5 18v-4.5h4.5",
  compare: "M4 6h7v12H4zM13 6h7v12h-7zM15.5 12h2M6.5 12h2",
  panel: "M4 5h16v14H4zM9.5 5v14",
  develop:
    "M4 7h7M15 7h5M13 5a2 2 0 1 0 0 4a2 2 0 0 0 0-4zM4 17h3M11 17h9M9 15a2 2 0 1 0 0 4a2 2 0 0 0 0-4zM4 12h11M19 12h1M17 10a2 2 0 1 0 0 4a2 2 0 0 0 0-4z",
  crop: "M7 3v14h14M3 7h14v14",
  people:
    "M9 5.500a3.200 3.200 0 1 0 0 6.400a3.200 3.200 0 0 0 0-6.400zM3 19c0-3.300 2.700-5 6-5s6 1.700 6 5M16 6a2.700 2.700 0 1 1 0 5.400M17.500 14.300c2.200.5 3.500 2 3.500 4.200",
  gradient: "M4 5h16v14H4zM8 5v14M12 5v14M12 8h8M12 12h8M12 16h8",
  oval: "M12 6c5 0 8.500 2.700 8.500 6s-3.500 6-8.500 6-8.500-2.700-8.500-6 3.500-6 8.500-6zM12 9.500c2.500 0 4 1.100 4 2.500s-1.500 2.500-4 2.500-4-1.100-4-2.500 1.500-2.500 4-2.500z",
  brush:
    "M20 4c-5 2-9 6-10.500 9l2 2C14.500 13.500 18.500 9 20 4zM8.500 14.500c-2.500 0-2 3-4.500 4.500 3 1.500 6.500.5 6.500-2.500",
  seen: "M3 12c2.500-4.500 5.500-6.500 9-6.500s6.500 2 9 6.500c-2.500 4.500-5.500 6.500-9 6.500S5.500 16.500 3 12zM12 9.500a2.500 2.500 0 1 0 0 5a2.500 2.500 0 0 0 0-5z",
  hidden:
    "M3 12c2.500-4.500 5.500-6.500 9-6.500s6.500 2 9 6.500c-2.500 4.500-5.500 6.500-9 6.500S5.500 16.500 3 12zM5 19L19 5",
  redo: "M15 6l4.500 4.500L15 15M19.500 10.500H10a5 5 0 0 0 0 10h3",
  paste: "M8 5H6v15h12V5h-2M9 3.500h6v3H9zM9 11h6M9 14.500h6",
  turnLeft: "M9 13h10v7H9zM5 12a6 6 0 0 1 6-6h3M11.500 3L14.500 6l-3 3",
  turnRight: "M5 13h10v7H5zM19 12a6 6 0 0 0-6-6h-3M12.500 3L9.500 6l3 3",
  play: "M8 5.500v13l10.500-6.500z",
  pause: "M8.500 5.500v13M15.500 5.500v13",
  pipette:
    "M13 7l4 4M15 9l3.500-3.500a1.800 1.800 0 0 0-2.500-2.500L12.500 6.500M14 8l-8.500 8.500L4.500 19.500l3-1L16 10M5.500 18.500L4 20",
  mirror: "M12 4v16M9 7.500L3.500 17H9zM15 7.500L20.500 17H15z",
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
