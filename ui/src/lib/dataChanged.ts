// "Recorded data changed" signal inside the page (for example after a
// category was assigned and history was re-categorized). Every resource
// reloads on it, so tables, charts and the timeline show the new colours.

export const DATA_CHANGED = 'lac:data-changed';

export function notifyDataChanged(): void {
  window.dispatchEvent(new Event(DATA_CHANGED));
}

export function onDataChanged(handler: () => void): () => void {
  window.addEventListener(DATA_CHANGED, handler);
  return () => window.removeEventListener(DATA_CHANGED, handler);
}
