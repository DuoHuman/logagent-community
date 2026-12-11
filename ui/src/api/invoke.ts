// The one place that talks to the backend.
//
// - Inside Tauri: @tauri-apps/api invoke.
// - With VITE_MOCK=1 (dev only): fixtures from ./mock, loaded lazily so they
//   never reach a production bundle.
// - In a plain browser without mock mode: every call fails with
//   UnavailableError, and screens show their "unavailable" state.

import { invoke as tauriInvoke } from '@tauri-apps/api/tauri';

export type Args = Record<string, unknown>;

/** The backend has no such command (yet), or there is no backend at all. */
export class UnavailableError extends Error {
  constructor(public readonly command: string, cause?: unknown) {
    super(`command unavailable: ${command}`);
    this.name = 'UnavailableError';
    if (cause !== undefined) (this as { cause?: unknown }).cause = cause;
  }
}

/** The command exists but returned an error. */
export class CommandError extends Error {
  constructor(public readonly command: string, message: string) {
    super(message);
    this.name = 'CommandError';
  }
}

export const MOCK = import.meta.env.VITE_MOCK === '1';

export function isTauri(): boolean {
  return typeof window !== 'undefined' && '__TAURI_IPC__' in window;
}

function errorText(e: unknown): string {
  if (typeof e === 'string') return e;
  if (e instanceof Error) return e.message;
  try {
    return JSON.stringify(e);
  } catch {
    return String(e);
  }
}

async function raw<T>(cmd: string, args?: Args): Promise<T> {
  if (MOCK) {
    const mock = await import('./mock');
    return mock.mockInvoke<T>(cmd, args);
  }
  if (!isTauri()) throw new UnavailableError(cmd);
  return tauriInvoke<T>(cmd, args);
}

/** Tauri v1 rejects an unregistered command with "command <name> not found". */
export function isMissingCommand(e: unknown, cmd: string): boolean {
  return typeof e === 'string' && e === `command ${cmd} not found`;
}

/**
 * Call a backend command. A command this build does not have (or no backend
 * at all) raises UnavailableError, so the screen shows "not available";
 * any other failure is a real CommandError.
 */
export async function call<T>(cmd: string, args?: Args): Promise<T> {
  try {
    return await raw<T>(cmd, args);
  } catch (e) {
    if (e instanceof UnavailableError) throw e;
    if (isMissingCommand(e, cmd)) throw new UnavailableError(cmd, e);
    throw new CommandError(cmd, errorText(e));
  }
}
