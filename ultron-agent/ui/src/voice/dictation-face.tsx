import { useEffect } from "react";
import { useAui, useAuiState } from "@assistant-ui/react";
import { cn } from "@/lib/utils";
import { Face } from "./face";

/** On the chat screen: the face, while your words are written in the box. */
export function DictationFace({ over }: { over: boolean }) {
  const aui = useAui();
  const status = useAuiState((s) => s.composer.dictation?.status.type);

  const text = useAuiState((s) => s.composer.text);

  useEffect(() => {
    if (!status) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape" && e.key !== "Enter") return;
      if ((e.target as HTMLElement).closest?.("button, [role=menu], [role=listbox], [role=dialog]")) return;
      e.preventDefault();
      if (e.key === "Enter" && aui.composer.getState().canSend) aui.composer.send();
      else aui.composer.stopDictation();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [status, aui]);

  if (!status) return null;
  const face = (
    <div className="animate-in fade-in zoom-in-75 pointer-events-auto flex flex-col items-center duration-300">
      <button
        type="button"
        onClick={() => aui.composer.stopDictation()}
        aria-label="Stop listening"
        title="Stop listening"
        className="cursor-pointer rounded-full outline-none focus-visible:ring-2"
      >
        <Face state={status === "running" ? "listen" : "wake"} heard={text} className="w-[min(20rem,42vh)]" />
      </button>
      <p role="status" className="text-muted-foreground mt-1 mb-4 text-[13px]">
        {status === "running" ? "Listening. Enter sends, Esc stops." : "Opening the microphone…"}
      </p>
    </div>
  );
  return over ? (
    <div
      className={cn(
        "bg-background/85 animate-in fade-in pointer-events-none absolute inset-0 z-10 grid place-items-center pb-28 backdrop-blur-sm duration-200",
      )}
    >
      {face}
    </div>
  ) : (
    <div className="mx-auto">{face}</div>
  );
}
