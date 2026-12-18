import type { DotRoomMessageView } from "$lib/api/dot-accounts";

export interface DetectedSubagentSession {
  id: string;
  topic: string;
  model: string;
  effort: string;
  isDefault: boolean;
}

export interface RoomRequestToken {
  seq: number;
  accountId: string;
  roomId: string;
}

export class RoomRequestGuard {
  private seq = 0;
  private currentAccountId = "";
  private currentRoomId = "";

  setContext(accountId: string, roomId: string): number {
    this.currentAccountId = accountId;
    this.currentRoomId = roomId;
    this.seq += 1;
    return this.seq;
  }

  begin(accountId: string, roomId: string): RoomRequestToken {
    this.currentAccountId = accountId;
    this.currentRoomId = roomId;
    this.seq += 1;
    return { seq: this.seq, accountId, roomId };
  }

  isCurrent(token: RoomRequestToken): boolean {
    return (
      token.seq === this.seq &&
      token.accountId === this.currentAccountId &&
      token.roomId === this.currentRoomId
    );
  }

  invalidate(): void {
    this.seq += 1;
  }
}

export function reconcileRoomMessages(
  current: DotRoomMessageView[],
  incoming: DotRoomMessageView[],
  mode: "replace" | "merge",
): DotRoomMessageView[] {
  if (mode === "replace") {
    return [...incoming];
  }
  if (!incoming.length) {
    return current;
  }
  const latestIds = new Set(incoming.map((m) => m.id));
  const oldestIncomingAt = incoming[0].createdAt;
  const preservedOlder = current.filter(
    (m) => !latestIds.has(m.id) && m.createdAt <= oldestIncomingAt,
  );
  return [...preservedOlder, ...incoming];
}

export function prependEarlierMessages(
  current: DotRoomMessageView[],
  older: DotRoomMessageView[],
): { next: DotRoomMessageView[]; addedCount: number } {
  const existingIds = new Set(current.map((m) => m.id));
  const fresh = older.filter((m) => !existingIds.has(m.id));
  if (fresh.length === 0) {
    return { next: current, addedCount: 0 };
  }
  return { next: [...fresh, ...current], addedCount: fresh.length };
}

export function parseDetectedSubagents(messages: DotRoomMessageView[]): DetectedSubagentSession[] {
  const byId = new Map<string, DetectedSubagentSession>();
  let defaultId = "";
  for (const msg of messages) {
    if (msg.sender === "user" || !msg.text) continue;
    const lines = msg.text.split(/\r?\n/);
    for (const rawLine of lines) {
      const line = rawLine.trim();
      if (!line) continue;
      if (/陪跑任务|GPT-6\s*Luna/i.test(line)) continue;

      const lsMatch =
        /^[-*•]\s*`?([a-zA-Z0-9._-]{2,64})`?\s*[｜|]\s*([^｜|]+?)\s*[｜|]\s*(.+)$/.exec(line);
      if (lsMatch) {
        const id = lsMatch[1].trim();
        if (id && !/^(未确认|unknown)$/i.test(id)) {
          const topic = lsMatch[2].trim();
          const metaRaw = lsMatch[3].trim();
          const isDef = metaRaw.includes("当前默认主代理");
          const metaClean = metaRaw
            .replace(/[（(][^）)]*当前默认主代理[^）)]*[）)]/g, "")
            .trim();
          const [modelPart, effortPart] = metaClean.split("/").map((s) => s.trim());
          const prev = byId.get(id);
          byId.set(id, {
            id,
            topic: topic || prev?.topic || "",
            model: modelPart || prev?.model || "",
            effort: effortPart || prev?.effort || "",
            isDefault: isDef,
          });
          if (isDef) defaultId = id;
        }
        continue;
      }

      const idMatch = /标识\s*[=:：]\s*`?([a-zA-Z0-9._-]{2,64})`?/.exec(line);
      if (idMatch) {
        const id = idMatch[1].trim();
        if (id && !/^(未确认|unknown)$/i.test(id)) {
          const topicM = /主题\s*[=:：]\s*([^｜|\n]+)/.exec(line);
          const modelM = /模型\s*[=:：]\s*([^｜|\n]+)/.exec(line);
          const effortM = /推理程度\s*[=:：]\s*([^｜|\n]+)/.exec(line);
          const prev = byId.get(id);
          byId.set(id, {
            id,
            topic: topicM?.[1]?.trim() || prev?.topic || "",
            model: modelM?.[1]?.trim() || prev?.model || "",
            effort: effortM?.[1]?.trim() || prev?.effort || "",
            isDefault: false,
          });
          if (line.includes("主任务") || line.includes("独立任务 1")) {
            defaultId = id;
          }
        }
      }

      const switchM = /按标识续聊[（(]\s*`?([a-zA-Z0-9._-]{2,64})`?/.exec(line);
      if (switchM?.[1]) {
        defaultId = switchM[1].trim();
      }
    }
  }
  const list = Array.from(byId.values());
  if (!defaultId && list.length > 0) {
    defaultId = list[list.length - 1].id;
  }
  return list.map((item) => ({ ...item, isDefault: item.id === defaultId })).reverse();
}

export function applySubagentResumePrefix(draft: string, subagentId: string): string {
  const trimmed = draft.trimStart();
  const activeMatch = /^[!！]@([a-zA-Z0-9._-]+)(?:\s|$)/.exec(trimmed);
  if (activeMatch?.[1] === subagentId) {
    return trimmed.replace(/^[!！]@[a-zA-Z0-9._-]+\s*/, "");
  }
  const currentPrefixRe =
    /^[!！](?:@[a-zA-Z0-9._-]+|[nN]?[2-6]?(?:me|Me|ME|[lLhHxXmMuUpP])?)\s*/;
  if (currentPrefixRe.test(trimmed)) {
    return trimmed.replace(currentPrefixRe, `!@${subagentId} `);
  }
  return `!@${subagentId} ${draft}`;
}
