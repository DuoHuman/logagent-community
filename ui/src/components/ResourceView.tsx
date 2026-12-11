import type { ReactNode } from 'react';
import { CircleAlert, Construction } from 'lucide-react';
import type { Resource } from '../hooks/useResource';
import { useT } from '../i18n';
import { Button } from './Button';
import { EmptyState } from './EmptyState';

interface ResourceViewProps<T> {
  resource: Resource<T>;
  children: (data: T) => ReactNode;
  /** Shown when the backend has no such command yet. */
  unavailableTitle?: string;
  unavailableText?: string;
  compact?: boolean;
}

/** Loading, error and "not available yet" states around a data view. */
export function ResourceView<T>({ resource, children, unavailableTitle, unavailableText, compact }: ResourceViewProps<T>) {
  const t = useT();
  if (resource.status === 'unavailable') {
    return (
      <EmptyState compact={compact} icon={<Construction size={compact ? 20 : 28} />} title={unavailableTitle ?? t('state.unavailable.title')}>
        {unavailableText ?? t('state.unavailable.text')}
      </EmptyState>
    );
  }
  if (resource.status === 'error' && resource.data === undefined) {
    return (
      <EmptyState
        compact={compact}
        icon={<CircleAlert size={compact ? 20 : 28} />}
        title={t('state.error.title')}
        action={<Button size="sm" onClick={resource.reload}>{t('action.retry')}</Button>}
      >
        <span className="mono">{resource.error}</span>
      </EmptyState>
    );
  }
  if (resource.data === undefined) {
    return <div className="loading" role="status" aria-live="polite">{t('state.loading')}</div>;
  }
  return <>{children(resource.data)}</>;
}
