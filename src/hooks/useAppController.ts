import { useCallback, useEffect, useRef, useState } from "react";
import { cancelOperation, choosePath, commandError, getAppSnapshot } from "@/lib/tauri";
import type { GitProgress } from "@/lib/tauri";
import type { AppSnapshot, CommandError } from "@/types";

export type Operation =
  | "setup"
  | "clone"
  | "pull"
  | "push"
  | "link"
  | "targets"
  | "refresh"
  | "sync"
  | "import"
  | "project";

export function useAppController() {
  const [snapshot, setSnapshot] = useState<AppSnapshot | null>(null);
  const [error, setError] = useState<CommandError | null>(null);
  const [operation, setOperation] = useState<Operation | null>(null);
  const [transferId, setTransferId] = useState<number | null>(null);
  const [choosing, setChoosing] = useState(false);
  const [verified, setVerified] = useState(false);
  const inFlight = useRef<Promise<void> | null>(null);
  const dialogOpen = useRef(false);
  const current = useRef<{ snapshot: AppSnapshot | null; verified: boolean }>({
    snapshot: null,
    verified: false,
  });

  const apply = useCallback((next: AppSnapshot) => {
    current.current = { snapshot: next, verified: true };
    setSnapshot(next);
    setVerified(true);
    setError(next.configurationError ?? null);
  }, []);

  const invalidate = useCallback(() => {
    current.current.verified = false;
    setVerified(false);
  }, []);

  // The ref changes synchronously, before React renders disabled controls. Reads,
  // mutations and focus refreshes therefore share one request boundary.
  const start = useCallback((kind: Operation, work: () => Promise<void>) => {
    if (inFlight.current) return inFlight.current;
    setOperation(kind);
    const request = Promise.resolve()
      .then(work)
      .finally(() => {
        inFlight.current = null;
        setOperation(null);
      });
    inFlight.current = request;
    return request;
  }, []);

  const refresh = useCallback(
    () =>
      start("refresh", async () => {
        invalidate();
        try {
          apply(await getAppSnapshot());
        } catch (reason) {
          setError(commandError(reason));
        }
      }),
    [apply, invalidate, start],
  );

  const run = useCallback(
    (kind: Operation, job: (onProgress: GitProgress) => Promise<AppSnapshot>) => {
      if (inFlight.current || (current.current.snapshot && !current.current.verified))
        return Promise.resolve();
      return start(kind, async () => {
        invalidate();
        setError(null);
        let acceptingProgress = true;
        const onProgress: GitProgress = (id) => {
          if (acceptingProgress) setTransferId(id);
        };
        try {
          apply(await job(onProgress));
        } catch (reason) {
          acceptingProgress = false;
          setTransferId(null);
          const failure = commandError(reason);
          try {
            apply(await getAppSnapshot());
            setError(failure);
          } catch {
            setError({
              ...failure,
              detail: [
                failure.detail,
                "The current state could not be verified. Refresh before retrying.",
              ]
                .filter(Boolean)
                .join(" "),
            });
          }
        } finally {
          acceptingProgress = false;
          setTransferId(null);
        }
      });
    },
    [apply, invalidate, start],
  );

  const choose = useCallback(
    async (title: string, directory: boolean, callback: (path: string) => void | Promise<void>) => {
      if (inFlight.current || dialogOpen.current) return;
      dialogOpen.current = true;
      setChoosing(true);
      try {
        const path = await choosePath(title, directory);
        if (path) await callback(path);
      } catch (reason) {
        setError(commandError(reason));
      } finally {
        dialogOpen.current = false;
        setChoosing(false);
      }
    },
    [],
  );

  const cancel = useCallback(() => {
    if (transferId === null) return;
    void cancelOperation(transferId).catch((reason) => setError(commandError(reason)));
  }, [transferId]);

  useEffect(() => {
    const timer = window.setTimeout(() => void refresh(), 0);
    const onFocus = () => {
      if (!inFlight.current && !dialogOpen.current) void refresh();
    };
    window.addEventListener("focus", onFocus);
    return () => {
      window.clearTimeout(timer);
      window.removeEventListener("focus", onFocus);
    };
  }, [refresh]);

  return {
    snapshot,
    error,
    operation,
    busy: operation !== null || choosing,
    verified,
    refresh,
    run,
    choose,
    cancel: transferId === null ? undefined : cancel,
  };
}
