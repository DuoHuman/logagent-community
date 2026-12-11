// Load data from the backend with explicit loading / error / unavailable
// states. "unavailable" means the command does not exist in this build.

import { useCallback, useEffect, useRef, useState } from 'react';
import type { DependencyList } from 'react';
import { UnavailableError } from '../api/invoke';
import { onDataChanged } from '../lib/dataChanged';

export type Resource<T> =
  | { status: 'loading'; data: T | undefined; reload: () => void }
  | { status: 'ready'; data: T; reload: () => void }
  | { status: 'error'; data: T | undefined; error: string; reload: () => void }
  | { status: 'unavailable'; data: undefined; reload: () => void };

type State<T> =
  | { status: 'loading'; data: T | undefined }
  | { status: 'ready'; data: T }
  | { status: 'error'; data: T | undefined; error: string }
  | { status: 'unavailable'; data: undefined };

export function useResource<T>(load: () => Promise<T>, deps: DependencyList, pollMs?: number): Resource<T> {
  const [state, setState] = useState<State<T>>({ status: 'loading', data: undefined });
  const [tick, setTick] = useState(0);
  const loadRef = useRef(load);
  loadRef.current = load;

  const reload = useCallback(() => setTick((n) => n + 1), []);
  useEffect(() => onDataChanged(reload), [reload]);

  useEffect(() => {
    let alive = true;
    const run = () => {
      loadRef
        .current()
        .then((data) => alive && setState({ status: 'ready', data }))
        .catch((e: unknown) => {
          if (!alive) return;
          if (e instanceof UnavailableError) setState({ status: 'unavailable', data: undefined });
          else
            setState((prev) => ({
              status: 'error',
              data: prev.data,
              error: e instanceof Error ? e.message : String(e),
            }));
        });
    };
    setState((prev) => ({ status: 'loading', data: prev.data }));
    run();
    const timer = pollMs ? window.setInterval(run, pollMs) : undefined;
    return () => {
      alive = false;
      if (timer) window.clearInterval(timer);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [...deps, tick, pollMs]);

  return { ...state, reload } as Resource<T>;
}
