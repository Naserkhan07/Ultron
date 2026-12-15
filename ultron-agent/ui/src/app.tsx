import { AssistantRuntimeProvider } from "@assistant-ui/react";
import { Toaster } from "sonner";
import { ModelContext, ThinkingProvider } from "./controls";
import { Shell } from "./shell/shell";
import { useUltron } from "./use-ultron";

export function App() {
  const { runtime, model, chooseModel, online, approvals, answerApproval } = useUltron();
  return (
    <AssistantRuntimeProvider runtime={runtime}>
      <ModelContext.Provider value={{ model, chooseModel }}>
        <ThinkingProvider>
          <div className="h-dvh overflow-hidden">
            <Shell online={online} approvals={approvals} answerApproval={answerApproval} />
          </div>
        </ThinkingProvider>
        <Toaster />
      </ModelContext.Provider>
    </AssistantRuntimeProvider>
  );
}
