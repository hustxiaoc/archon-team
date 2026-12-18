import { useCallback, useEffect, useRef, useState } from "react";

export function useApiQuery<T>(key: string, loader: () => Promise<T>, intervalMs = 2000) {
  const [data, setData] = useState<T | undefined>();
  const [error, setError] = useState<string>();
  const [loading, setLoading] = useState(true);
  const loaderRef = useRef(loader);
  loaderRef.current = loader;

  const refresh = useCallback(async () => {
    try {
      const value = await loaderRef.current();
      setData(value);
      setError(undefined);
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Request failed");
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    setData(undefined);
    setLoading(true);
    void refresh();
    if (intervalMs <= 0) return undefined;
    const timer = window.setInterval(() => void refresh(), intervalMs);
    return () => window.clearInterval(timer);
  }, [key, refresh, intervalMs]);

  return { data, error, loading, refresh };
}
