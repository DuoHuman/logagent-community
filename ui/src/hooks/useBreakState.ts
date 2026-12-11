// Break state: loaded once, then kept live by the "break-state" event that
// feat/c4-breaks emits every second. Without events (mock mode) it polls.

import { useCallback, useEffect, useState } from 'react';
import { EVENTS, api } from '../api/contracts';
import type { BreakState } from '../api/contracts';
import { MOCK } from '../api/invoke';
import { onEvent } from '../lib/events';
import { useResource } from './useResource';
import type { Resource } from './useResource';

export interface BreakStateValue {
  res: Resource<BreakState>;
  /** Latest state: from the event stream or the last command result. */
  state: BreakState | undefined;
  /** Run an action that returns the new state (postpone, skip, ...). */
  run: (action: () => Promise<BreakState>) => Promise<void>;
  busy: boolean;
  error: string | null;
}

export function useBreakState(): BreakStateValue {
  const res = useResource(api.getBreakState, [], MOCK ? 1000 : undefined);
  const [live, setLive] = useState<BreakState | undefined>(undefined);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => onEvent<BreakState>(EVENTS.breakState, setLive), []);
  useEffect(() => {
    if (res.status === 'ready') setLive(res.data);
  }, [res.status, res.data]);

  const run = useCallback(async (action: () => Promise<BreakState>) => {
    setBusy(true);
    setError(null);
    try {
      setLive(await action());
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  }, []);

  return { res, state: res.status === 'unavailable' ? undefined : live ?? res.data, run, busy, error };
}
