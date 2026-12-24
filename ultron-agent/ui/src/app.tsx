import { useEffect, useRef, useState, type ReactNode } from "react";
import { AssistantRuntimeProvider } from "@assistant-ui/react";
import { Toaster } from "sonner";
import { ThinkingProvider } from "./controls";
import { canFloat, companionChat, isCompanion, toWindow } from "./desktop-window";
import { Shell } from "./shell/shell";
import { useUltron } from "./use-ultron";
import { VoicePage } from "./voice/voice-page";
import { takeCall, useWakeWord } from "./voice/wake";

/** Runs `action` when the desktop program sends `name`. */
function useWindowEvent(name: string, action: (event: Event) => void) {
  const now = useRef(action);
  now.current = action;
  useEffect(() => {
    const listen = (event: Event) => now.current(event);
    window.addEventListener(name, listen);
    return () => window.removeEventListener(name, listen);
  }, [name]);
}

export function App() {
  const ultron = useUltron();
  const { runtime, online, approvals, answerApproval, chatId, openChat, rewindLastUser } = ultron;

  // "Hey Ultron" opens the face with what was said after it.
  const wake = useWakeWord(() => {
    if (canFloat) toWindow.float(chatId);
    else window.dispatchEvent(new Event("ultron:voice"));
  });
  useWindowEvent("ultron:quiet", () => wake.listen());
  // What was said belongs to the chat that is still being opened.
  const [opened, setOpened] = useState(!(isCompanion && companionChat));
  const [call] = useState(() => (isCompanion ? takeCall() : undefined));
  useWindowEvent("ultron:toggle", () => (isCompanion ? toWindow.restore(chatId) : canFloat && (wake.leave(), toWindow.float(chatId))));
  // The companion is closed: go on here with the chat it had.
  useWindowEvent("ultron:chat", (event) => {
    const chat = (event as CustomEvent<string>).detail;
    if (chat) openChat(chat);
    wake.listen();
  });
  useEffect(() => {
    if (isCompanion && companionChat) void openChat(companionChat).finally(() => setOpened(true));
    // Only when the companion opens.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const provide = (children: ReactNode) => (
    <AssistantRuntimeProvider runtime={runtime}>
      <ThinkingProvider>{children}</ThinkingProvider>
      {isCompanion ? null : <Toaster />}
    </AssistantRuntimeProvider>
  );
  if (isCompanion)
    return provide(<VoicePage floating first={(opened && call?.text) || undefined} onQuiet={call ? toWindow.hide : undefined} approvals={approvals} answerApproval={answerApproval} onReplaceTurn={rewindLastUser} onClose={() => toWindow.restore(chatId)} />);
  return provide(
    <div className="h-dvh overflow-hidden">
      <Shell listening={wake.on} online={online} approvals={approvals} answerApproval={answerApproval} onReplaceTurn={rewindLastUser} chatId={chatId} />
    </div>,
  );
}
