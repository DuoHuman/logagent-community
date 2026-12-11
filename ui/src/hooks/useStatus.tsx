// App status (recorder, AW server, autostart), polled so the top bar stays
// right when tracking is paused from the tray.

import { createContext, useCallback, useContext, useState } from 'react';
import type { ReactNode } from 'react';
import { getStatus, setTracking } from '../api/commands';
import type { AppStatus } from '../api/types';
import { useResource } from './useResource';
import type { Resource } from './useResource';

const POLL_MS = 5000;

interface StatusValue {
  status: Resource<AppStatus>;
  toggling: boolean;
  toggleError: string | null;
  setTrackingEnabled: (enabled: boolean) => Promise<void>;
}

const StatusContext = createContext<StatusValue | null>(null);

export function StatusProvider({ children }: { children: ReactNode }) {
  const status = useResource(getStatus, [], POLL_MS);
  const [toggling, setToggling] = useState(false);
  const [toggleError, setToggleError] = useState<string | null>(null);
  const { reload } = status;

  const setTrackingEnabled = useCallback(
    async (enabled: boolean) => {
      setToggling(true);
      setToggleError(null);
      try {
        await setTracking(enabled);
      } catch (e) {
        setToggleError(e instanceof Error ? e.message : String(e));
      } finally {
        setToggling(false);
        reload();
      }
    },
    [reload],
  );

  return (
    <StatusContext.Provider value={{ status, toggling, toggleError, setTrackingEnabled }}>
      {children}
    </StatusContext.Provider>
  );
}

export function useStatus(): StatusValue {
  const v = useContext(StatusContext);
  if (!v) throw new Error('useStatus outside StatusProvider');
  return v;
}
