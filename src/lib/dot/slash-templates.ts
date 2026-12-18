export interface DotSlashTemplate {
  id: string;
  command: string;
  title: string;
  prompt: string;
}

const STORAGE_KEY = "dot_workbench_slash_templates_v1";

export const DEFAULT_SLASH_TEMPLATES: DotSlashTemplate[] = [
  {
    id: "router-continue",
    command: "go",
    title: "! 续聊当前主代理 (6.3 Astra)",
    prompt: "! ",
  },
  {
    id: "router-ultra",
    command: "nu",
    title: "!nu 新开 Ultra 深度任务",
    prompt: "!nu ",
  },
  {
    id: "router-3m",
    command: "3m",
    title: "!3m 并行 3 路 Max 对比方案",
    prompt: "!3m ",
  },
  {
    id: "router-ls",
    command: "ls",
    title: "!ls 查看历史主代理标识列表",
    prompt: "!ls",
  },
  {
    id: "mcp-plan",
    command: "plan",
    title: "MCP 先建计划再改代码",
    prompt:
      "请先调用 @Coding Tools MCP 的 workspace_list 确认工作区并用 planning_manage 制定计划，再读取相关代码并实施修改，完成后给出改动摘要：",
  },
  {
    id: "checkpoint",
    command: "checkpoint",
    title: "保存开发检查点",
    prompt:
      "请调用 @Coding Tools MCP 的 history_manage 保存本次阶段开发检查点，简明记录已完成改动、未决事项与下一步计划。",
  },
  {
    id: "by-type-md",
    command: "md",
    title: "按题型整理成完整 Markdown",
    prompt:
      "请将以上内容按题型/知识点系统分类，整理成结构清晰、可直接背诵与练习的完整 Markdown 文档并作为附件发送给我：",
  },
  {
    id: "export-pdf",
    command: "pdf",
    title: "排版导出高清 PDF",
    prompt:
      "请把当前文档整理排版为清晰可搜索、适合打印/平板背诵的高清 PDF 文件并发送给我，保留原 Markdown。",
  },
  {
    id: "deep-check",
    command: "review",
    title: "深度纠错与查漏",
    prompt:
      "请从严审阅以上内容，逐条指出逻辑漏洞、事实错误、遗漏要点与可改进之处，并直接给出修正后的完整版本：",
  },
  {
    id: "schedule-new",
    command: "schedule",
    title: "创建 Dot 定时任务",
    prompt: "请为我创建一个定时任务：每天早上 08:30 自动执行以下内容并汇报结果：\n",
  },
];

export function loadSlashTemplates(): DotSlashTemplate[] {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return DEFAULT_SLASH_TEMPLATES.map((t) => ({ ...t }));
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed) || parsed.length === 0) {
      return DEFAULT_SLASH_TEMPLATES.map((t) => ({ ...t }));
    }
    const valid = parsed.filter(
      (item): item is DotSlashTemplate =>
        Boolean(item) &&
        typeof item.id === "string" &&
        typeof item.command === "string" &&
        typeof item.title === "string" &&
        typeof item.prompt === "string",
    );
    const existingIds = new Set(valid.map((item) => item.id));
    const newlyAddedRouter = DEFAULT_SLASH_TEMPLATES.filter(
      (item) => item.id.startsWith("router-") && !existingIds.has(item.id),
    );
    return newlyAddedRouter.length > 0 ? [...newlyAddedRouter, ...valid] : valid;
  } catch {
    return DEFAULT_SLASH_TEMPLATES.map((t) => ({ ...t }));
  }
}

export function saveSlashTemplates(templates: DotSlashTemplate[]): void {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(templates));
  } catch {
    // ignore storage quota errors
  }
}
