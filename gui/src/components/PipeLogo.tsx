/**
 * PipeLogo — the Pipeline direction's mark.
 *
 * Three circles on a horizontal axis: a solid one on the left, two
 * outlined ones to the right, connected by short hyphens. Reads as
 * "stack of branches on a line" — matches the horizontal Pipeline
 * timeline below it. Color comes in as a prop so the consumer can
 * match it to its surrounding text.
 *
 * Source: redesign-stackd/project/app/pipeline.jsx > PipeLogo.
 */

interface PipeLogoProps {
  /** Currently passed via inline style for use against any background. */
  color: string;
  size?: number;
}

export function PipeLogo({ color, size = 20 }: PipeLogoProps) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 20 20"
      fill="none"
      aria-hidden="true"
    >
      <circle cx="4" cy="10" r="2.4" fill={color} />
      <circle cx="10" cy="10" r="2.4" fill="none" stroke={color} strokeWidth="1.3" />
      <circle cx="16" cy="10" r="2.4" fill="none" stroke={color} strokeWidth="1.3" />
      <line x1="6.5" y1="10" x2="7.5" y2="10" stroke={color} strokeWidth="1.3" />
      <line x1="12.5" y1="10" x2="13.5" y2="10" stroke={color} strokeWidth="1.3" />
    </svg>
  );
}
