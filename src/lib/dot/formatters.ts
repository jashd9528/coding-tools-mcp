import type { DotActivityTopicView, DotLibraryFileView } from "$lib/api/dot-accounts";

export function formatDotClockTime(iso: string): string {
  if (!iso) return "";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return "";
  return d.toLocaleTimeString("zh-CN", {
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
    hour12: false,
  });
}

export function formatDotStepTime(iso: string): string {
  if (!iso) return "";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return d.toLocaleString("zh-CN", {
    month: "numeric",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  });
}

export function formatDotFileSize(bytes: number | null): string {
  if (!bytes || bytes <= 0) return "";
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export function formatDotShortDate(iso: string): string {
  if (!iso) return "";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return "";
  return `${d.getMonth() + 1}/${d.getDate()} ${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
}

export function formatDotEnvStatus(raw: string | null | undefined): string {
  const s = (raw || "").toLowerCase();
  if (s === "connected" || s === "active") return "在线已连接";
  if (s === "ready") return "已就绪";
  if (s === "running") return "运行中";
  if (s === "paused") return "已暂停";
  if (s === "starting" || s === "creating" || s === "pending") return "启动中";
  if (s === "stopped" || s === "idle") return "已休眠";
  return raw || "待机";
}

export function formatDotFileBadge(file: DotLibraryFileView): string {
  const mime = file.mimeType.toLowerCase();
  const name = file.name.toLowerCase();
  if (mime === "application/pdf" || name.endsWith(".pdf")) return "PDF";
  if (mime === "text/html" || /\.html?$/i.test(name)) return "HTML";
  if (mime === "image/svg+xml" || name.endsWith(".svg")) return "SVG";
  if (mime === "text/markdown" || /\.(md|markdown)$/i.test(name)) return "MD";
  if (mime.startsWith("image/") || file.category === "image") return "图片";
  const ext = name.includes(".") ? name.split(".").pop()?.toUpperCase() : "";
  return ext && ext.length <= 5 ? ext : "文件";
}

export function dotDateGroupLabel(iso: string): string {
  if (!iso) return "更早";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return "更早";
  const now = new Date();
  const todayStart = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
  const dayStart = new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
  const diffDays = Math.round((todayStart - dayStart) / 86400000);
  if (diffDays <= 0) return "今天";
  if (diffDays === 1) return "昨天";
  if (diffDays <= 7) return "最近 7 天";
  return `${d.getMonth() + 1} 月`;
}

export function dotTopicStatusColorClass(topic: DotActivityTopicView): string {
  const st = topic.status.toLowerCase();
  if (st === "complete" || st === "completed") return "text-[var(--ui-success)]";
  if (st === "in_progress" || st === "running" || topic.isShimmering) return "text-[var(--ui-accent)]";
  if (st.includes("attention") || st === "blocked") return "text-[var(--ui-warning)]";
  return "text-[var(--ui-text-muted)]";
}

export function dotTopicStatusLabel(topic: DotActivityTopicView): string {
  const st = topic.status.toLowerCase();
  if (st === "complete" || st === "completed") return "已完成";
  if (st === "in_progress" || st === "running" || topic.isShimmering) return "进行中";
  if (st.includes("attention") || st === "blocked") return "待处理";
  return topic.status;
}
