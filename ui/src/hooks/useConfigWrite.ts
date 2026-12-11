// Run a settings write (a command that saves config.json) with a busy flag
// and the backend's error message; reload the config afterwards either way.

import { useCallback, useState } from 'react';
import type { AppConfig } from '../api/types';

export function useConfigWrite(reload: () => void) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const run = useCallback(
    async (write: () => Promise<AppConfig>): Promise<AppConfig | null> => {
      setBusy(true);
      setError(null);
      try {
        return await write();
      } catch (e) {
        setError(e instanceof Error ? e.message : String(e));
        return null;
      } finally {
        setBusy(false);
        reload();
      }
    },
    [reload],
  );
  return { busy, error, run };
}
