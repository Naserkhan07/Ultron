"use client";

import { AuiIf, ThreadPrimitive, useAuiState } from "@assistant-ui/react";
import type { ReactNode } from "react";
import { cn } from "@/lib/utils";

const SUGGESTIONS = [
  { label: "What's open on my PC", prompt: "List the windows that are open on my desktop, then tell me what each app is." },
  { label: "Today's tech news", prompt: "Open https://news.ycombinator.com in your browser and give me the five top stories with links." },
  { label: "Look in my workspace", prompt: "List the files in your workspace and tell me what each one is for." },
  { label: "Plan a project", prompt: "Objective: plan a small project to learn Rust in two weeks. Ask the architect for the plan and the critic to review it." },
  { label: "Ask three models", prompt: "Use the round table to ask several models: what is the best way to learn a language in three months? Then combine the answers." },
  { label: "Weather in Tokyo", prompt: "What's the weather in Tokyo today? Look it up." },
  { label: "Control an app", prompt: "Open Character Map, tell me which controls it has, and then close it." },
  { label: "Search my notes", prompt: "Search your memory and tell me what you know about me." },
  { label: "Remember my style", prompt: "Remember that I like short answers in plain words." },
] as const;

const suggestionChipClass =
  "border-foreground/10 bg-background text-muted-foreground hover:border-foreground/25 hover:text-foreground rounded-control h-8 border px-3 text-[13px] transition-colors";

export function Suggestions(): ReactNode {
  const isComposerEmpty = useAuiState((s) => s.composer.isEmpty);

  return (
    // Typing hides the suggestions without unmounting them: the empty view is
    // centred, so collapsing a block this tall moves the composer out from
    // under the cursor. inert keeps the hidden chips out of the tab order.
    <div
      inert={!isComposerEmpty}
      className={cn(
        "animate-in fade-in mx-auto flex max-w-[34rem] flex-wrap items-center justify-center gap-2 transition-opacity duration-200 motion-reduce:animate-none",
        !isComposerEmpty && "opacity-0",
      )}
    >
      {SUGGESTIONS.map((suggestion) => (
        <ThreadPrimitive.Suggestion
          key={suggestion.prompt}
          prompt={suggestion.prompt}
          send
          className={suggestionChipClass}
        >
          {suggestion.label}
        </ThreadPrimitive.Suggestion>
      ))}
    </div>
  );
}

export function FollowUps(): ReactNode {
  const suggestions = useAuiState((s) => s.thread.suggestions);

  return (
    <AuiIf
      condition={(s) =>
        !s.thread.isEmpty &&
        !s.thread.isRunning &&
        s.thread.suggestions.length > 0
      }
    >
      <div className="animate-in fade-in flex [scrollbar-width:none] gap-2 overflow-x-auto duration-200 motion-reduce:animate-none [&::-webkit-scrollbar]:hidden">
        {suggestions.map((suggestion) => (
          <ThreadPrimitive.Suggestion
            key={suggestion.prompt}
            prompt={suggestion.prompt}
            send
            className={cn(suggestionChipClass, "shrink-0 whitespace-nowrap")}
          >
            {suggestion.prompt}
          </ThreadPrimitive.Suggestion>
        ))}
      </div>
    </AuiIf>
  );
}
