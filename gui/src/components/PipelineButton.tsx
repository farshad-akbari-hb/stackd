/**
 * PipelineButton — shadcn Button sized to the Pipeline design source.
 *
 * The redesign's buttons are bigger than shadcn's defaults. Every CTA
 * in `app/pipeline.jsx` ends up with the same core spec:
 *   height ≈ 36px, fontSize 13, fontWeight 500, borderRadius 6.
 *
 * Horizontal padding varies by context — see the `density` prop. The
 * empty-state CTAs are slightly larger (h 40 / px 22 / text 13.5) so
 * they read as the headline action on an otherwise sparse page.
 *
 * We keep shadcn's variant system (default / outline / ghost / …) for
 * colors + hover semantics; this wrapper only overrides the dimension
 * tokens.
 */

import { Button } from "@/components/ui/button";
import { cn } from "@/lib/utils";

type ButtonProps = React.ComponentProps<typeof Button>;

export type PipelineButtonDensity = "default" | "wide" | "dialog" | "empty";

interface PipelineButtonProps extends Omit<ButtonProps, "size"> {
  density?: PipelineButtonDensity;
}

/** Tailwind class fragments per density bucket. Kept here so the
 *  three call-site styles ride together — bump them in one place. */
const DENSITY_CLASSES: Record<PipelineButtonDensity, string> = {
  // outline + ghost buttons in toolbars / row actions
  default: "h-9 px-3.5 text-[13px] font-medium",
  // primary CTAs (Merge stack, Review changes →)
  wide: "h-9 px-4 text-[13px] font-medium",
  // dialog footer (Cancel / Confirm)
  dialog: "h-9 px-[18px] text-[13px] font-medium",
  // empty-state / onboarding hero buttons
  empty: "h-10 px-[22px] text-[13.5px] font-medium",
};

export function PipelineButton({
  density = "default",
  className,
  ...rest
}: PipelineButtonProps) {
  return (
    <Button
      // size=undefined keeps shadcn's `default` variant out of the way;
      // we override every dimension via className below.
      className={cn("rounded-[6px]", DENSITY_CLASSES[density], className)}
      {...rest}
    />
  );
}
