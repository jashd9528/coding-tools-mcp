import { computed, ref, type Ref } from "vue";
import type { DotRoomMessageView } from "$lib/api/dot-accounts";

export function useDotStars(
  accountId: () => string,
  dotLabel: () => string,
  messages: Ref<DotRoomMessageView[]>,
  formatTime: (iso: string) => string,
) {
  const starredIds = ref<string[]>([]);
  const showStarredOnly = ref(false);

  function starStorageKey(id: string): string {
    return `dot_starred_msgs_v1_${id}`;
  }

  function loadStarredForAccount(id: string) {
    try {
      const raw = localStorage.getItem(starStorageKey(id));
      const arr = raw ? JSON.parse(raw) : [];
      starredIds.value = Array.isArray(arr)
        ? arr.filter((x): x is string => typeof x === "string")
        : [];
    } catch {
      starredIds.value = [];
    }
  }

  function toggleStarMessage(msgId: string) {
    const exists = starredIds.value.includes(msgId);
    const next = exists
      ? starredIds.value.filter((id) => id !== msgId)
      : [...starredIds.value, msgId];
    starredIds.value = next;
    try {
      localStorage.setItem(starStorageKey(accountId()), JSON.stringify(next));
    } catch {
      // ignore storage errors
    }
  }

  const starredIdSet = computed(() => new Set(starredIds.value));
  const starredMessagesInRoom = computed(() =>
    messages.value.filter((m) => starredIdSet.value.has(m.id)),
  );
  const displayedMessages = computed(() =>
    showStarredOnly.value ? starredMessagesInRoom.value : messages.value,
  );

  function buildMergedConversationMarkdown(): { title: string; markdown: string } {
    const source =
      starredMessagesInRoom.value.length > 0 ? starredMessagesInRoom.value : messages.value;
    const isStarred = starredMessagesInRoom.value.length > 0;
    const label = dotLabel();
    const header = `# ${label} · ${isStarred ? `收藏精选 (${source.length} 条)` : `对话导出 (${source.length} 条)`}\n\n`;
    const body = source
      .map((m) => {
        const who = m.sender === "user" ? "我" : label;
        const ts = formatTime(m.createdAt);
        const atts = m.attachments.length
          ? `\n\n> 附件：${m.attachments.map((a) => a.name).join(" · ")}`
          : "";
        return `## ${who} · ${ts}\n\n${(m.text || "").trim()}${atts}`;
      })
      .join("\n\n---\n\n");
    const stamp = new Date().toISOString().replace(/[:T]/g, "-").slice(0, 16);
    return {
      title: isStarred ? `dot-notes/starred-${stamp}.md` : `dot-notes/chat-${stamp}.md`,
      markdown: `${header}${body}\n`,
    };
  }

  return {
    starredIds,
    showStarredOnly,
    starredIdSet,
    starredMessagesInRoom,
    displayedMessages,
    loadStarredForAccount,
    toggleStarMessage,
    buildMergedConversationMarkdown,
  };
}
