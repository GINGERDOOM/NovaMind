import { useId } from "react";

export function Logo({ size = 40, className }: { size?: number; className?: string }) {
  const id = useId().replace(/:/g, "");
  return (
    <svg
      className={className}
      width={size}
      height={size}
      viewBox="0 0 48 48"
      fill="none"
      role="img"
      aria-label="NovaMind"
    >
      <defs>
        <linearGradient id={`nm-a-${id}`} x1="10" y1="40" x2="36" y2="8" gradientUnits="userSpaceOnUse">
          <stop offset="0" stopColor="#22d3ee" />
          <stop offset="0.5" stopColor="#38bdf8" />
          <stop offset="1" stopColor="#8b5cf6" />
        </linearGradient>
        <filter id={`nm-g-${id}`} x="-40%" y="-40%" width="180%" height="180%">
          <feGaussianBlur stdDeviation="1.6" result="blur" />
          <feMerge>
            <feMergeNode in="blur" />
            <feMergeNode in="SourceGraphic" />
          </feMerge>
        </filter>
      </defs>
      <g stroke={`url(#nm-a-${id})`} strokeWidth="7.4" strokeLinecap="round" strokeLinejoin="round" filter={`url(#nm-g-${id})`}>
        <path d="M14.4 35.2V13.6c0-1.6 1.3-2.9 2.9-2.9" />
        <path d="M14.4 30.6c0 2.7 2.2 4.9 4.9 4.9" />
        <path d="M18 32.6 33.2 14" />
        <path d="M33.2 13.5v21.4" />
      </g>
    </svg>
  );
}
