/**
 * The program around this page (launcher/src/main.rs). In an ordinary browser
 * there is none, and the companion is not offered.
 */
const ipc = (window as { ipc?: { postMessage(message: string): void } }).ipc;

const query = new URLSearchParams(location.search);

/** Whether this page is the small face that floats over other apps. */
export const isCompanion = query.has("companion");
export const companionChat = query.get("chat") || undefined;

export const canFloat = Boolean(ipc) && !isCompanion;

export const toWindow = {
  /** Show the companion, going on with this chat. */
  float: (chat?: string) => ipc?.postMessage(`float:${chat ?? ""}`),
  /** Close the companion and show the main window with this chat. */
  restore: (chat?: string) => ipc?.postMessage(`restore:${chat ?? ""}`),
  /** Close the companion and leave the main window as it is. */
  hide: () => ipc?.postMessage("hide:"),
  /** Take the keyboard to type here, or give it back to the app it came from. */
  keys: (on: boolean) => ipc?.postMessage(`keys:${on ? "on" : "off"}`),
  size: (width: number, height: number) => ipc?.postMessage(`size:${Math.ceil(width)},${Math.ceil(height)}`),
  /** The parts of the page that show something. The window is cut to them. */
  shape: (boxes: [number, number, number, number][]) =>
    ipc?.postMessage(`shape:${boxes.map(([x, y, w, h]) => [Math.floor(x), Math.floor(y), Math.ceil(x + w), Math.ceil(y + h)].join(",")).join(";")}`),
  /** Move it with the mouse, held at this point of the page. */
  drag: (x: number, y: number) => ipc?.postMessage(`drag:${Math.round(x)},${Math.round(y)}`),
};
