import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";

const source = (relPath) => readFile(new URL(`../${relPath}`, import.meta.url), "utf8");

test("Dot multi-account workbench wires isolated WebView2 profiles, native drag-drop/paste, and modal occlusion guards", async () => {
  const [cargo, rustCore, rustCmds, rustLib, tsApi, composable, view, appVue, shellVue, routerTs, searchTs] =
    await Promise.all([
      source("src-tauri/Cargo.toml"),
      source("src-tauri/src/dot_accounts.rs"),
      source("src-tauri/src/commands/dot_accounts.rs"),
      source("src-tauri/src/lib.rs"),
      source("src/lib/api/dot-accounts.ts"),
      source("src/lib/dot/use-dot-accounts.ts"),
      source("src/views/DotWorkbenchView.vue"),
      source("src/App.vue"),
      source("src/components/AppShell.vue"),
      source("src/router.ts"),
      source("src/lib/global-search.ts"),
    ]);

  assert.match(cargo, /tauri\s*=\s*\{[^}]*"unstable"/);

  const expectedCommands = [
    "list_dot_accounts",
    "create_dot_account",
    "update_dot_account",
    "delete_dot_account",
    "activate_dot_webview",
    "resize_dot_webview",
    "hide_all_dot_webviews",
    "navigate_dot_webview",
    "reload_dot_webview",
    "popout_dot_webview",
    "hibernate_dot_webview",
    "list_dot_prompt_presets",
    "import_dot_account_auth",
    "clear_dot_account_auth",
    "import_local_codex_auth",
    "list_official_dots",
    "sync_dot_room",
    "send_dot_room_message",
    "stop_dot_room_watch",
    "list_dot_connectors",
    "install_dot_mcp_connector",
    "delete_dot_connector_link",
    "get_dot_account_instructions",
    "save_dot_account_instructions",
    "fetch_dot_room_image",
    "dispatch_dot_multi_message",
    "react_dot_room_message",
    "list_dot_activity_topics",
    "get_dot_activity_topic_detail",
    "delete_dot_activity_topic",
    "get_dot_env_status",
    "control_dot_runtime",
    "list_dot_library_files",
    "download_dot_library_file",
    "fetch_dot_library_file_bytes",
    "negotiate_dot_cloud_browser_sdp",
    "list_dot_room_messages_before",
    "list_dot_automations",
    "set_dot_automation_enabled",
    "delete_dot_automation",
    "save_dot_artifact_to_workspace",
    "refresh_dot_account_at",
    "peek_dot_accounts_latest",
    "list_dot_workspace_files",
    "read_dot_workspace_file_upload",
    "transcribe_dot_audio",
    "capture_dot_desktop_screenshot",
    "list_dot_workspace_changes",
    "read_dot_workspace_change_detail",
  ];
  for (const cmd of expectedCommands) {
    assert.ok(new RegExp(`pub\\s+(?:async\\s+)?fn\\s+${cmd}\\b`).test(rustCmds), `missing Rust command: ${cmd}`);
    assert.ok(rustLib.includes(cmd), `command not registered in generate_handler!: ${cmd}`);
    assert.ok(tsApi.includes(`"${cmd}"`), `command not wrapped in TS API: ${cmd}`);
  }

  // Per-account isolation + native web capabilities (drag-drop files, paste images, OAuth popups, proxy)
  assert.ok(rustCmds.includes(".data_directory(profile_dir)"));
  assert.ok(rustCmds.includes(".data_store_identifier("));
  assert.ok(rustCmds.includes(".disable_drag_drop_handler()"));
  assert.ok(rustCmds.includes("NewWindowResponse::Allow"));
  assert.ok(rustCmds.includes(".proxy_url(proxy)"));
  assert.ok(rustCmds.includes(".user_agent(CLEAN_DESKTOP_UA)"));
  assert.ok(rustCmds.includes("expand_cookies_for_webview2"));
  assert.ok(rustCmds.includes(".set_cookie(cookie)"));
  assert.ok(rustCmds.includes("build_at_init_script"));
  assert.ok(rustCore.includes("parse_imported_auth"));

  // Anti-Codex-quota 6.3 Astra prompt presets
  assert.ok(rustCore.includes("astra-63-persistent-safe"));
  assert.ok(rustCore.includes("astra-63-persistent-mcp"));
  assert.ok(rustCore.includes("禁止创建支持该模式的 Codex 任务"));

  // Frontend modal occlusion & route lifecycle guards
  assert.ok(view.includes("ResizeObserver"));
  assert.ok(view.includes("onBeforeRouteLeave"));
  assert.ok(view.includes("dot-webview-resume"));
  assert.ok(view.includes("anyLocalModalOpen"));
  assert.ok(composable.includes("hideAllDotWebviews"));
  assert.ok(appVue.includes("hideAllDotWebviews"));
  assert.ok(appVue.includes("dot-webview-resume"));
  assert.ok(shellVue.includes("Dot 多账号"));
  assert.ok(shellVue.includes("sidebarCollapsed"));
  assert.ok(view.includes("railCollapsed"));
  assert.ok(view.includes("导入 AT / Session"));
  assert.ok(!view.includes("DotNativeChatPanel"));
  assert.ok(!view.includes("Orbit 直选模型"));
  assert.ok(view.includes("DotRoomSyncPanel"));
  const roomPanel = await source("src/components/dot/DotRoomSyncPanel.vue");
  const [
    rightDrawer,
    pluginModal,
    instrModal,
    handoffModal,
    saveWsModal,
    attachWsModal,
    slashModal,
    voiceComposable,
    starsComposable,
  ] = await Promise.all([
    source("src/components/dot/DotRightDrawer.vue"),
    source("src/components/dot/DotPluginManagerModal.vue"),
    source("src/components/dot/DotInstructionsModal.vue"),
    source("src/components/dot/DotHandoffModal.vue"),
    source("src/components/dot/DotSaveToWorkspaceModal.vue"),
    source("src/components/dot/DotWorkspaceAttachModal.vue"),
    source("src/components/dot/DotSlashTemplatesModal.vue"),
    source("src/lib/dot/use-dot-voice.ts"),
    source("src/lib/dot/use-dot-stars.ts"),
  ]);
  assert.ok(roomPanel.includes("dot-room-sync"));
  assert.ok(roomPanel.includes("installDotMcpConnector"));
  assert.ok(roomPanel.includes("testConnectorInDot"));
  assert.ok(roomPanel.includes("DotInstructionsModal"));
  assert.ok(instrModal.includes("saveDotAccountInstructions"));
  assert.ok(pluginModal.includes("installDotMcpConnector"));
  assert.ok(roomPanel.includes("fetchDotRoomImage"));
  assert.ok(roomPanel.includes("renderDotMarkdown"));
  assert.ok(roomPanel.includes("katex/dist/katex.min.css"));
  assert.ok(roomPanel.includes("dispatchDotMultiMessage"));
  assert.ok(roomPanel.includes("dot-collab-event"));
  assert.ok(roomPanel.includes("reactDotRoomMessage"));
  assert.ok(roomPanel.includes("listDotActivityTopics"));
  assert.ok(roomPanel.includes("controlDotRuntime"));
  assert.ok(roomPanel.includes("DotRightDrawer"));
  assert.ok(rightDrawer.includes("隐藏定时"));
  assert.ok(roomPanel.includes("handleSelectOptionCard"));
  assert.ok(roomPanel.includes("rebindConnectorToLiveTunnel"));
  assert.ok(roomPanel.includes("listDotLibraryFiles"));
  assert.ok(roomPanel.includes("downloadDotLibraryFile"));
  assert.ok(roomPanel.includes("dot-solid-popover"));
  assert.ok(roomPanel.includes("DotFilePreviewPane"));
  assert.ok(roomPanel.includes("DotCloudBrowserPane"));
  assert.ok(roomPanel.includes("DotMessageMinimap"));
  assert.ok(roomPanel.includes("DotDropdownSelect"));
  assert.ok(rightDrawer.includes("getDotActivityTopicDetail"));
  assert.ok(rightDrawer.includes("deleteDotActivityTopic"));
  assert.ok(roomPanel.includes("loadEarlierMessages"));
  assert.ok(roomPanel.includes("syncTunnelAcrossAllAccounts"));
  assert.ok(roomPanel.includes("requestPeerReviewForMessage"));
  assert.ok(handoffModal.includes("submitHandoff"));
  assert.ok(roomPanel.includes("listDotAutomations"));
  assert.ok(roomPanel.includes("loadSlashTemplates"));
  assert.ok(slashModal.includes("addCustomSlashTemplate"));
  assert.ok(saveWsModal.includes("saveDotArtifactToWorkspace"));
  assert.ok(starsComposable.includes("toggleStarMessage"));
  assert.ok(attachWsModal.includes("readDotWorkspaceFileUpload"));
  assert.ok(voiceComposable.includes("transcribeDotAudio"));
  const voiceRec = await source("src/lib/dot/voice-recorder.ts");
  assert.ok(voiceRec.includes("startVoiceRecording"));
  const tts = await source("src/lib/dot/speech-tts.ts");
  assert.ok(tts.includes("toggleSpeakMessage"));
  const cache = await source("src/lib/dot/room-cache.ts");
  assert.ok(cache.includes("searchAllCachedMessages"));
  const annotator = await source("src/components/dot/DotScreenshotAnnotatorModal.vue");
  assert.ok(annotator.includes("drawArrowHead"));
  const wsPane = await source("src/components/dot/DotWorkspacePreviewPane.vue");
  assert.ok(wsPane.includes("readDotWorkspaceChangeDetail"));
  const previewPane = await source("src/components/dot/DotFilePreviewPane.vue");
  assert.ok(previewPane.includes("fetchDotLibraryFileBytes"));
  assert.ok(previewPane.includes("提出修改意见"));
  assert.ok(previewPane.includes("printMarkdownToPdf"));
  assert.ok(previewPane.includes("DotPdfCanvasViewer"));
  const pdfViewer = await source("src/components/dot/DotPdfCanvasViewer.vue");
  assert.ok(pdfViewer.includes("pdfjs-dist"));
  assert.ok(pdfViewer.includes("runPdfTextSearch"));
  assert.ok(pdfViewer.includes("commitPageJump"));
  const roomState = await source("src/lib/dot/room-state.ts");
  assert.ok(roomState.includes("RoomRequestGuard"));
  assert.ok(roomState.includes("reconcileRoomMessages"));
  const browserPane = await source("src/components/dot/DotCloudBrowserPane.vue");
  assert.ok(browserPane.includes("negotiateDotCloudBrowserSdp"));
  const cuaPanel = await source("src/components/settings/CuaDriverPanel.vue");
  assert.ok(cuaPanel.includes("applyCuaDriverPolicy"));
  assert.ok(cuaPanel.includes("emergencyStopCuaDriver"));
  const cuaCmds = await source("src-tauri/src/commands/cua_driver.rs");
  for (const cmd of [
    "get_cua_driver_status",
    "install_cua_driver",
    "list_cua_running_apps",
    "apply_cua_driver_policy",
    "emergency_stop_cua_driver",
  ]) {
    assert.ok(cuaCmds.includes(`fn ${cmd}(`), `missing Cua Driver Rust command: ${cmd}`);
    assert.ok(rustLib.includes(`${cmd},`), `missing Cua Driver lib.rs registration: ${cmd}`);
  }
  const gwHandlers = await source("src-tauri/src/mcp/gateway_handlers.rs");
  assert.ok(gwHandlers.includes('"dot_list_peers"'));
  assert.ok(gwHandlers.includes('"dot_delegate_task"'));
  assert.ok(routerTs.includes('path: "/dot"'));
  assert.ok(searchTs.includes("page-dot-workbench"));
});

test("renderDotMarkdown renders LaTeX formulas via KaTeX, preserves Markdown, and escapes raw HTML", async () => {
  const ts = await import("typescript");
  const src = await source("src/lib/dot/render-markdown.ts");
  const code = ts.default
    .transpileModule(src, {
      compilerOptions: { module: ts.default.ModuleKind.ESNext, target: ts.default.ScriptTarget.ES2022 },
    })
    .outputText.replace('from "katex"', `from ${JSON.stringify(import.meta.resolve("katex"))}`);
  const mod = await import(`data:text/javascript;base64,${Buffer.from(code).toString("base64")}`);
  const sample = [
    "这张是**旋转侧面积**，曲线 \\(y=f(x)\\) 绕 \\(x\\) 轴转。",
    "\\[",
    "S=2\\pi\\int_a^b f(x)\\sqrt{1+[f'(x)]^2}\\,dx.",
    "\\]",
    "<script>alert(1)</script>",
  ].join("\n");
  const html = mod.renderDotMarkdown(sample);
  assert.ok(html.includes("<strong>旋转侧面积</strong>"));
  assert.ok(html.includes("katex-display"), "display LaTeX block must render with KaTeX");
  assert.ok(html.includes("katex"), "inline LaTeX must render with KaTeX");
  assert.ok(!html.includes("<script>"), "raw HTML script tags must be escaped");
  assert.ok(html.includes("&lt;script&gt;"));
  const linkHtml = mod.renderDotMarkdown(
    "见 https://pan.quark.cn/s/a88d64ba65e9#/share/docpdf/1b41589f3cc24937a61c27399756d4e2。",
  );
  assert.ok(
    linkHtml.includes(
      'href="https://pan.quark.cn/s/a88d64ba65e9#/share/docpdf/1b41589f3cc24937a61c27399756d4e2"',
    ),
  );
  assert.ok(linkHtml.includes("</a>。"));
});
