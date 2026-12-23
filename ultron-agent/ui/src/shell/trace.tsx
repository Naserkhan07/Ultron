"use client";

import type { ToolCallMessagePartProps } from "@assistant-ui/react";
import type { ReactNode } from "react";
import { ShimmerLabel } from "@/components/assistant-ui/elements/surfaces";
import { cn } from "@/lib/utils";
import { CollapsibleTrigger } from "@/components/ui/collapsible";
import {
  formatUnknownValue,
  ToolFallback,
  ToolFallbackContent,
  ToolFallbackRoot,
} from "@/components/assistant-ui/elements/tool-fallback.aui";
import { TraceMarker, formatDuration, useToolDuration } from "./trace-line";

export const disclosureContentClass =
  "border-foreground/10 ms-[5px] border-s ps-4";

export function DisclosureTrigger({
  live,
  label,
  detail,
  meta,
}: {
  live: boolean;
  label: string;
  detail?: string;
  meta?: string | undefined;
}): ReactNode {
  return (
    <CollapsibleTrigger className="group/trigger my-1 flex max-w-full items-baseline gap-2 text-left font-mono text-[12px] outline-none [font-variant-ligatures:none] focus-visible:underline">
      <TraceMarker
        live={live}
        className="group-data-open/trigger:rotate-90 group-data-panel-open/trigger:rotate-90"
      />
      <span className="text-muted-foreground group-hover/trigger:text-foreground min-w-0 truncate transition-colors">
        {live ? (
          <ShimmerLabel>
            {label}
            {detail ? ` ${detail}` : null}
          </ShimmerLabel>
        ) : (
          <>
            {label}
            {detail ? ` ${detail}` : null}
          </>
        )}
      </span>
      {meta ? <span className="text-muted-foreground/50 shrink-0">{meta}</span> : null}
    </CollapsibleTrigger>
  );
}

const blockClass =
  "text-muted-foreground max-h-64 overflow-auto font-mono text-[12px] leading-relaxed whitespace-pre-wrap wrap-anywhere";

/**
 * One line per call, as in the assistant-ui demo. It also opens, to show what
 * was asked and what came back, and it turns into the approval card when
 * Ultron needs a yes or no.
 */
export function ToolCall(props: ToolCallMessagePartProps): ReactNode {
  const { toolName, args, argsText, result, isError, status, approval } = props;
  const isRunning = status?.type === "running";
  const duration = useToolDuration(isRunning);
  if (approval) return <ToolFallback {...props} />;

  return (
    <ToolFallbackRoot>
      <DisclosureTrigger
        live={isRunning}
        label={isRunning ? "running" : isError ? "failed" : "ran"}
        detail={typeof args?.role === "string" ? args.role : toolName}
        meta={duration !== null ? formatDuration(duration) : undefined}
      />
      <ToolFallbackContent>
        <div className={cn(disclosureContentClass, "flex flex-col gap-2 pb-2")}>
          {argsText && argsText !== "{}" ? <pre className={blockClass}>{argsText}</pre> : null}
          {result !== undefined ? (
            <pre className={cn(blockClass, isError && "text-destructive")}>{formatUnknownValue(result)}</pre>
          ) : null}
        </div>
      </ToolFallbackContent>
    </ToolFallbackRoot>
  );
}
