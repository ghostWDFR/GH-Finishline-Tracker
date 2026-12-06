import { useEffect, useState } from "react";
import { api, errorText, type RemoteCheck, type RepoStatus } from "./api";

const cache = new Map<string, { at: number; value: RepoStatus | null; error?: string }>();
const inflight = new Map<string, Promise<void>>();
const listeners = new Set<() => void>();
const TTL = 60_000;

function load(path: string, force = false): Promise<void> {
  const c = cache.get(path);
  if (!force && c && Date.now() - c.at < TTL) return Promise.resolve();
  const existing = inflight.get(path);
  if (existing) return existing;
  const p = api
    .repoStatus(path)
    .then((value) => void cache.set(path, { at: Date.now(), value }))
    .catch((e) => void cache.set(path, { at: Date.now(), value: null, error: String(e) }))
    .finally(() => {
      inflight.delete(path);
      listeners.forEach((l) => l());
    });
  inflight.set(path, p);
  return p;
}

export function refreshRepo(path: string) {
  remote.delete(path);
  loadRemote(path);
  return load(path, true);
}

// ---- live remote comparison (git ls-remote: network, read-only), cached for 5 minutes

const remote = new Map<string, { at: number; value: RemoteCheck | null; error?: string }>();
const remoteInflight = new Set<string>();

function loadRemote(path: string) {
  const c = remote.get(path);
  if ((c && Date.now() - c.at < 5 * 60_000) || remoteInflight.has(path)) return;
  remoteInflight.add(path);
  listeners.forEach((l) => l());
  api
    .repoRemoteCheck(path)
    .then((value) => void remote.set(path, { at: Date.now(), value }))
    .catch((e) => void remote.set(path, { at: Date.now(), value: null, error: errorText(e) }))
    .finally(() => {
      remoteInflight.delete(path);
      listeners.forEach((l) => l());
    });
}

/** Live sync state with the remote. Only call for Git repositories that have a remote. */
export function useRemoteCheck(path: string | undefined, enabled: boolean) {
  const [, tick] = useState(0);
  useEffect(() => {
    const l = () => tick((n) => n + 1);
    listeners.add(l);
    if (path && enabled) loadRemote(path);
    return () => void listeners.delete(l);
  }, [path, enabled]);
  if (!path || !enabled) return { remote: null, checking: false };
  const c = remote.get(path);
  return { remote: c?.value ?? null, checking: remoteInflight.has(path), error: c?.error };
}

/** Read-only git status for a repository folder, cached for a minute. */
export function useRepoStatus(path: string | undefined) {
  const [, tick] = useState(0);
  useEffect(() => {
    const l = () => tick((n) => n + 1);
    listeners.add(l);
    if (path) load(path);
    return () => void listeners.delete(l);
  }, [path]);
  if (!path) return { status: null, loading: false };
  const c = cache.get(path);
  return { status: c?.value ?? null, loading: !c, error: c?.error };
}
