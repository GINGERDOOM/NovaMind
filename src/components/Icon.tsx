import type { SVGProps } from "react";

export type IconName =
  | "home"
  | "chat"
  | "research"
  | "tasks"
  | "automations"
  | "knowledge"
  | "tools"
  | "settings"
  | "send"
  | "attach"
  | "stop"
  | "plus"
  | "trash"
  | "download"
  | "upload"
  | "file"
  | "folder"
  | "link"
  | "copy"
  | "check"
  | "close"
  | "alert"
  | "shield"
  | "lock"
  | "cpu"
  | "database"
  | "clock"
  | "play"
  | "refresh"
  | "chevronRight"
  | "chevronDown"
  | "external"
  | "edit"
  | "search"
  | "sparkle"
  | "zap"
  | "minimize"
  | "maximize"
  | "document"
  | "archive"
  | "terminal"
  | "note"
  | "filter"
  | "globe"
  | "eye";

const paths: Record<IconName, React.ReactNode> = {
  home: <path d="M3.5 10.4 12 3.6l8.5 6.8V20a1.4 1.4 0 0 1-1.4 1.4h-4.3v-6.2H9.2v6.2H4.9A1.4 1.4 0 0 1 3.5 20z" />,
  chat: (
    <>
      <path d="M20.5 12a7.5 7.5 0 0 1-7.5 7.5H8.2L4 22.5v-4.3A7.5 7.5 0 0 1 9.5 4.5H13a7.5 7.5 0 0 1 7.5 7.5Z" />
      <path d="M8 9.5h8M8 13h5" />
    </>
  ),
  research: (
    <>
      <circle cx="10.5" cy="10.5" r="6.2" />
      <path d="M15.2 15.2 20.5 20.5" />
      <path d="M8.2 10.5h4.6M10.5 8.2v4.6" />
    </>
  ),
  tasks: (
    <>
      <rect x="3.5" y="3.5" width="17" height="17" rx="3.4" />
      <path d="m7.4 12.1 3 3 6.2-6.2" />
    </>
  ),
  automations: (
    <>
      <path d="M12 3.5 13.9 8l4.6 1.9L13.9 12l-1.9 4.5L10.1 12 5.5 10 10.1 8z" />
      <path d="M17.5 15.2l.9 2.1 2.1.9-2.1.9-.9 2.1-.9-2.1-2.1-.9 2.1-.9z" />
    </>
  ),
  knowledge: (
    <>
      <path d="M4 5.2c0-.9.7-1.6 1.6-1.6H11v15.8H5.6A1.6 1.6 0 0 1 4 17.8z" />
      <path d="M20 5.2c0-.9-.7-1.6-1.6-1.6H13v15.8h5.4a1.6 1.6 0 0 0 1.6-1.6z" />
    </>
  ),
  tools: (
    <>
      <path d="M14.5 6.4a4.2 4.2 0 0 0 5.3 5.3l-7.4 7.4a2.5 2.5 0 0 1-3.5-3.5z" />
      <path d="M6.2 4.6 8 6.4 6.4 8 4.6 6.2a3.6 3.6 0 0 1 1.6-1.6Z" />
    </>
  ),
  settings: (
    <>
      <circle cx="12" cy="12" r="3.2" />
      <path d="M19.4 14.2a7.8 7.8 0 0 0 0-4.4l1.8-1.2-2-3.4-2 .9a7.7 7.7 0 0 0-3.8-2.2L13 1.8h-4l-.4 2.1a7.7 7.7 0 0 0-3.8 2.2l-2-.9-2 3.4 1.8 1.2a7.8 7.8 0 0 0 0 4.4L1 15.4l2 3.4 2-.9a7.7 7.7 0 0 0 3.8 2.2l.4 2.1h4l.4-2.1a7.7 7.7 0 0 0 3.8-2.2l2 .9 2-3.4z" />
    </>
  ),
  send: <path d="M3.8 11.2 20.2 3.8 12.8 20.2l-2.2-6.8zM10.6 13.4l9.6-9.6" />,
  attach: <path d="m20 11.4-7.5 7.5a4.4 4.4 0 0 1-6.2-6.2l8-8a2.9 2.9 0 1 1 4.1 4.1l-7.9 7.9a1.5 1.5 0 0 1-2.1-2.1l7.2-7.2" />,
  stop: <rect x="6" y="6" width="12" height="12" rx="2.4" />,
  plus: <path d="M12 5v14M5 12h14" />,
  trash: (
    <>
      <path d="M4.5 7h15M9.5 7V4.8h5V7M6.8 7l.8 12.2h8.8L17.2 7" />
      <path d="M10.4 10.5v5.4M13.6 10.5v5.4" />
    </>
  ),
  download: <path d="M12 4v10.5M7.6 10.6 12 15l4.4-4.4M4.5 19.5h15" />,
  upload: <path d="M12 20V9.5M7.6 13.4 12 9l4.4 4.4M4.5 4.5h15" />,
  file: <path d="M13.5 3.5H6.8a1.8 1.8 0 0 0-1.8 1.8v13.4a1.8 1.8 0 0 0 1.8 1.8h10.4a1.8 1.8 0 0 0 1.8-1.8V8.5zM13.5 3.5V8.5h5" />,
  folder: <path d="M3.6 7.2c0-1 .8-1.8 1.8-1.8h4l1.8 2.2h7.4c1 0 1.8.8 1.8 1.8v7.4c0 1-.8 1.8-1.8 1.8H5.4c-1 0-1.8-.8-1.8-1.8z" />,
  link: <path d="M10.2 13.8a3.8 3.8 0 0 0 5.4 0l2.6-2.6a3.8 3.8 0 0 0-5.4-5.4l-1 1M13.8 10.2a3.8 3.8 0 0 0-5.4 0l-2.6 2.6a3.8 3.8 0 0 0 5.4 5.4l1-1" />,
  copy: (
    <>
      <rect x="8.5" y="8.5" width="11" height="11" rx="2" />
      <path d="M15.5 8.5v-2a2 2 0 0 0-2-2h-7a2 2 0 0 0-2 2v7a2 2 0 0 0 2 2h2" />
    </>
  ),
  check: <path d="m5 12.5 4.6 4.6L19 7.5" />,
  close: <path d="M6 6l12 12M18 6 6 18" />,
  alert: (
    <>
      <path d="M12 3.8 21 20H3z" />
      <path d="M12 9.5v4.6M12 17h.01" />
    </>
  ),
  shield: <path d="M12 3.2 19.5 6v5.8c0 4.2-3.1 7.5-7.5 9-4.4-1.5-7.5-4.8-7.5-9V6z" />,
  lock: (
    <>
      <rect x="4.5" y="10" width="15" height="10.5" rx="2.4" />
      <path d="M8.2 10V7.6a3.8 3.8 0 0 1 7.6 0V10" />
    </>
  ),
  cpu: (
    <>
      <rect x="6.5" y="6.5" width="11" height="11" rx="2.2" />
      <path d="M10 3.2v3.3M14 3.2v3.3M10 17.5v3.3M14 17.5v3.3M3.2 10h3.3M3.2 14h3.3M17.5 10h3.3M17.5 14h3.3" />
    </>
  ),
  database: (
    <>
      <ellipse cx="12" cy="6" rx="7.5" ry="3" />
      <path d="M4.5 6v12c0 1.7 3.4 3 7.5 3s7.5-1.3 7.5-3V6M4.5 12c0 1.7 3.4 3 7.5 3s7.5-1.3 7.5-3" />
    </>
  ),
  clock: (
    <>
      <circle cx="12" cy="12" r="8.4" />
      <path d="M12 7.4V12l3.2 2" />
    </>
  ),
  play: <path d="M8 5.2 18.5 12 8 18.8z" />,
  refresh: <path d="M20 12a8 8 0 1 1-2.6-5.9M20 4v4.5h-4.5" />,
  chevronRight: <path d="m9.5 5.5 6.5 6.5-6.5 6.5" />,
  chevronDown: <path d="m5.5 9.5 6.5 6.5 6.5-6.5" />,
  external: <path d="M13.5 4.5H19.5V10.5M19.5 4.5 11 13M17.5 14v4.2a1.8 1.8 0 0 1-1.8 1.8H5.3a1.8 1.8 0 0 1-1.8-1.8V7.8A1.8 1.8 0 0 1 5.3 6H9.5" />,
  edit: <path d="m4.5 19.5 1-4.4L16.2 4.4a2 2 0 0 1 2.8 0l.6.6a2 2 0 0 1 0 2.8L8.9 18.5zM14.5 6.2l3.3 3.3" />,
  search: (
    <>
      <circle cx="10.8" cy="10.8" r="6.3" />
      <path d="m15.6 15.6 4.9 4.9" />
    </>
  ),
  sparkle: <path d="M12 3.5 13.9 8l4.6 1.9L13.9 12l-1.9 4.5L10.1 12 5.5 10 10.1 8z" />,
  zap: <path d="M13.5 3 5.8 13.6h5.1L10 21l7.9-10.7h-5.2z" />,
  minimize: <path d="M5 12h14" />,
  maximize: <rect x="5.5" y="5.5" width="13" height="13" rx="2" />,
  document: (
    <>
      <path d="M13.5 3.5H6.8a1.8 1.8 0 0 0-1.8 1.8v13.4a1.8 1.8 0 0 0 1.8 1.8h10.4a1.8 1.8 0 0 0 1.8-1.8V8.5z" />
      <path d="M13.5 3.5V8.5h5M8.5 12h7M8.5 15.5h7" />
    </>
  ),
  archive: (
    <>
      <rect x="3.5" y="4.5" width="17" height="4.5" rx="1.2" />
      <path d="M5.2 9v9.2c0 1 .8 1.8 1.8 1.8h10c1 0 1.8-.8 1.8-1.8V9M9.8 13h4.4" />
    </>
  ),
  terminal: (
    <>
      <rect x="3.5" y="4.5" width="17" height="15" rx="2.4" />
      <path d="m7.5 10 2.8 2.6-2.8 2.6M12.5 15.2h4" />
    </>
  ),
  note: (
    <>
      <path d="M4.5 6.2c0-1 .8-1.7 1.7-1.7h11.6c1 0 1.7.8 1.7 1.7v7c0 1-.8 1.7-1.7 1.7h-6.6L6.7 19.5v-4.6H6.2c-1 0-1.7-.8-1.7-1.7z" />
      <path d="M8 8.2h8M8 11h5" />
    </>
  ),
  filter: <path d="M4 5.5h16l-6.2 7.3v6l-3.6-1.8v-4.2z" />,
  globe: (
    <>
      <circle cx="12" cy="12" r="8.4" />
      <path d="M3.6 12h16.8M12 3.6c2.3 2.3 3.4 5.2 3.4 8.4s-1.1 6.1-3.4 8.4c-2.3-2.3-3.4-5.2-3.4-8.4s1.1-6.1 3.4-8.4Z" />
    </>
  ),
  eye: (
    <>
      <path d="M2.8 12S6 6.4 12 6.4 21.2 12 21.2 12 18 17.6 12 17.6 2.8 12 2.8 12Z" />
      <circle cx="12" cy="12" r="2.8" />
    </>
  ),
};

interface IconProps extends SVGProps<SVGSVGElement> {
  name: IconName;
  size?: number;
}

export function Icon({ name, size = 18, ...rest }: IconProps) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={1.6}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      focusable="false"
      {...rest}
    >
      {paths[name]}
    </svg>
  );
}
