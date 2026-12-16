import { useEffect, useRef, type ReactNode } from "react";
import { AssistantRuntimeProvider } from "@assistant-ui/react";
import { Toaster } from "sonner";
import { ModelContext, ThinkingProvider } from "./controls";
import { canFloat, companionChat, isCompanion, toWindow } from "./desktop-window";
import { Shell } from "./shell/shell";
import { useUltron } from "./use-ultron";
import { VoicePage } from "./voice/voice-page";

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
  const { runtime, model, chooseModel, online, approvals, answerApproval, chatId, openChat } = ultron;

  useWindowEvent("ultron:toggle", () => (isCompanion ? toWindow.restore(chatId) : canFloat && toWindow.float(chatId)));
  // The companion is closed: go on here with the chat it had.
  useWindowEvent("ultron:chat", (event) => {
    const chat = (event as CustomEvent<string>).detail;
    if (chat) openChat(chat);
  });
  useEffect(() => {
    if (isCompanion && companionChat) openChat(companionChat);
    // Only when the companion opens.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const provide = (children: ReactNode) => (
    <AssistantRuntimeProvider runtime={runtime}>
      <ModelContext.Provider value={{ model, chooseModel }}>
        <ThinkingProvider>{children}</ThinkingProvider>
        {isCompanion ? null : <Toaster />}
      </ModelContext.Provider>
    </AssistantRuntimeProvider>
  );
  if (isCompanion)
    return provide(<VoicePage floating approvals={approvals} answerApproval={answerApproval} onClose={() => toWindow.restore(chatId)} />);
  return provide(
    <div className="h-dvh overflow-hidden">
      <Shell online={online} approvals={approvals} answerApproval={answerApproval} chatId={chatId} />
    </div>,
  );
}
