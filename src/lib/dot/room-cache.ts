import type { DotRoomMessageView } from "$lib/api/dot-accounts";

const DB_NAME = "dot_workbench_cache_v1";
const STORE_NAME = "account_rooms";
const DB_VERSION = 1;

export interface CachedAccountRoomRecord {
  accountId: string;
  accountName: string;
  dotName: string;
  roomId: string;
  updatedAt: number;
  messages: DotRoomMessageView[];
}

export interface GlobalCachedSearchHit {
  accountId: string;
  accountName: string;
  dotName: string;
  roomId: string;
  messageId: string;
  sender: string;
  createdAt: string;
  snippet: string;
}

function openCacheDb(): Promise<IDBDatabase | null> {
  if (typeof indexedDB === "undefined") return Promise.resolve(null);
  return new Promise((resolve) => {
    try {
      const req = indexedDB.open(DB_NAME, DB_VERSION);
      req.onupgradeneeded = () => {
        const db = req.result;
        if (!db.objectStoreNames.contains(STORE_NAME)) {
          db.createObjectStore(STORE_NAME, { keyPath: "accountId" });
        }
      };
      req.onsuccess = () => resolve(req.result);
      req.onerror = () => resolve(null);
    } catch {
      resolve(null);
    }
  });
}

export async function saveAccountRoomCache(record: CachedAccountRoomRecord): Promise<void> {
  const db = await openCacheDb();
  if (!db) return;
  // Merge with existing messages so older paginated messages stay cached offline
  const existing = await loadAccountRoomCache(record.accountId);
  let mergedMessages = record.messages;
  if (existing && existing.roomId === record.roomId && existing.messages.length > 0) {
    const byId = new Map<string, DotRoomMessageView>();
    for (const m of existing.messages) byId.set(m.id, m);
    for (const m of record.messages) byId.set(m.id, m);
    mergedMessages = Array.from(byId.values())
      .sort((a, b) => (a.createdAt || "").localeCompare(b.createdAt || ""))
      .slice(-400);
  }
  const payload: CachedAccountRoomRecord = {
    ...record,
    messages: mergedMessages,
    updatedAt: Date.now(),
  };
  await new Promise<void>((resolve) => {
    try {
      const tx = db.transaction(STORE_NAME, "readwrite");
      tx.objectStore(STORE_NAME).put(payload);
      tx.oncomplete = () => resolve();
      tx.onerror = () => resolve();
    } catch {
      resolve();
    }
  });
}

export async function loadAccountRoomCache(
  accountId: string,
): Promise<CachedAccountRoomRecord | null> {
  const db = await openCacheDb();
  if (!db) return null;
  return new Promise((resolve) => {
    try {
      const tx = db.transaction(STORE_NAME, "readonly");
      const req = tx.objectStore(STORE_NAME).get(accountId);
      req.onsuccess = () => resolve((req.result as CachedAccountRoomRecord | undefined) ?? null);
      req.onerror = () => resolve(null);
    } catch {
      resolve(null);
    }
  });
}

export async function searchAllCachedMessages(
  query: string,
  limit = 60,
): Promise<GlobalCachedSearchHit[]> {
  const q = query.trim().toLowerCase();
  if (!q) return [];
  const db = await openCacheDb();
  if (!db) return [];
  const allRecords = await new Promise<CachedAccountRoomRecord[]>((resolve) => {
    try {
      const tx = db.transaction(STORE_NAME, "readonly");
      const req = tx.objectStore(STORE_NAME).getAll();
      req.onsuccess = () => resolve((req.result as CachedAccountRoomRecord[] | undefined) ?? []);
      req.onerror = () => resolve([]);
    } catch {
      resolve([]);
    }
  });
  const hits: GlobalCachedSearchHit[] = [];
  for (const rec of allRecords) {
    for (let i = rec.messages.length - 1; i >= 0; i--) {
      const m = rec.messages[i];
      const text = m.text || "";
      const attNames = m.attachments.map((a) => a.name).join(" ");
      const hay = `${text}\n${attNames}`.toLowerCase();
      const idx = hay.indexOf(q);
      if (idx < 0) continue;
      const src = text || attNames;
      const sIdx = src.toLowerCase().indexOf(q);
      const start = Math.max(0, sIdx - 24);
      const end = Math.min(src.length, start + 110);
      hits.push({
        accountId: rec.accountId,
        accountName: rec.accountName,
        dotName: rec.dotName,
        roomId: rec.roomId,
        messageId: m.id,
        sender: m.sender,
        createdAt: m.createdAt,
        snippet: src.slice(start, end).replace(/\s+/g, " ").trim(),
      });
    }
  }
  hits.sort((a, b) => (b.createdAt || "").localeCompare(a.createdAt || ""));
  return hits.slice(0, limit);
}
