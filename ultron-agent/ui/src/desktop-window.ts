/**
 * The program around this page (launcher/src/main.rs). In an ordinary browser
 * there is none, and the companion is not offered.
 */
const ipc = (window as { ipc?: { postMessage(message: string): void } }).ipc;

const query = new URLSearchParams(location.search);

/** Whether this page is the small orb that floats over other apps. */
export const isCompanion = query.has("companion");
export const companionChat = query.get("chat") || undefined;

export const canFloat = Boolean(ipc) && !isCompanion;

export const toWindow = {
  /** Show the companion, going on with this chat. */
  float: (chat?: string) => ipc?.postMessage(`float:${chat ?? ""}`),
  /** Close the companion and show the main window with this chat. */
  restore: (chat?: string) => ipc?.postMessage(`restore:${chat ?? ""}`),
  height: (pixels: number) => ipc?.postMessage(`height:${Math.ceil(pixels)}`),
  drag: () => ipc?.postMessage("drag"),
};
