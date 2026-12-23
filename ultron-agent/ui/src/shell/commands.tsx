"use client";

import { QuoteIcon, SparklesIcon, TableIcon, UsersIcon } from "lucide-react";

// A command is sent inside the message. What each one means is told to the model
// in the agent's prompt (src/agents.rs): keep the two lists the same.
export const HOME_COMMANDS = [
  {
    id: "team",
    type: "command",
    label: "/team",
    description: "The whole team works on a goal",
    icon: "team",
  },
  {
    id: "table",
    type: "command",
    label: "/table",
    description: "Answer as a markdown table",
    icon: "table",
  },
  {
    id: "cite",
    type: "command",
    label: "/cite",
    description: "Cite the web pages and files used",
    icon: "cite",
  },
  {
    id: "simple",
    type: "command",
    label: "/simple",
    description: "Explain it plainly, without jargon",
    icon: "simple",
  },
] as const;

export const COMMAND_ICONS = {
  team: UsersIcon,
  table: TableIcon,
  cite: QuoteIcon,
  simple: SparklesIcon,
};
