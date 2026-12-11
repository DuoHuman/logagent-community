// Open a web page or mail link in the user's browser / mail program.
//
// Inside Tauri this goes through the shell `open` API, which the
// allowlist in tauri.conf.json limits to https:// and mailto: links.
// Outside Tauri (mock mode, plain browser) a new tab is opened.

import { open } from '@tauri-apps/api/shell';
import { isTauri } from '../api/invoke';

/** Only these schemes are ever opened. */
export function isAllowedLink(url: string): boolean {
  return /^(https:\/\/|mailto:)/i.test(url);
}

export async function openExternal(url: string): Promise<void> {
  if (!isAllowedLink(url)) throw new Error(`refused to open ${url}`);
  if (isTauri()) {
    await open(url);
    return;
  }
  window.open(url, '_blank', 'noopener,noreferrer');
}
