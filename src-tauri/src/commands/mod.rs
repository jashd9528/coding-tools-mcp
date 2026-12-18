mod agent_context;
mod app_info;
mod computer;
mod cua_driver;
pub(crate) mod dot_accounts;
mod frp_profiles;
mod global_gateway;
mod history;
mod lan_peers;
mod logs;
mod planning;
pub(crate) mod runtime;
mod runtime_settings;
mod secrets;
mod software;
mod tool_audit;
pub(crate) mod ui_memory;
mod upstream_mcp;
mod usage;
pub(crate) mod window_chrome;
mod workspace;

pub use agent_context::{scan_agent_context, scan_global_agent_context};
pub use app_info::{check_app_update, open_url};
pub use computer::{
    approve_computer_screen_request, decide_computer_sensitive_action, enable_computer_access,
    get_computer_screen_status, list_computer_available_apps, pause_computer_access,
    request_computer_accessibility_permission, request_computer_screen_permission,
    resume_computer_access, revoke_computer_screen_access,
};
pub use cua_driver::{
    apply_cua_driver_policy, emergency_stop_cua_driver, get_cua_driver_status, install_cua_driver,
    list_cua_running_apps,
};
pub use dot_accounts::{
    activate_dot_webview, capture_dot_desktop_screenshot, clear_dot_account_auth,
    control_dot_runtime, create_dot_account, delete_dot_account, delete_dot_activity_topic,
    delete_dot_automation, delete_dot_connector_link, dispatch_dot_multi_message,
    download_dot_library_file, fetch_dot_library_file_bytes, fetch_dot_room_image,
    get_dot_account_instructions, get_dot_activity_topic_detail, get_dot_env_status,
    hibernate_dot_webview, hide_all_dot_webviews, import_dot_account_auth, import_local_codex_auth,
    install_dot_mcp_connector, list_dot_accounts, list_dot_activity_topics, list_dot_automations,
    list_dot_connectors, list_dot_library_files, list_dot_prompt_presets,
    list_dot_room_messages_before, list_dot_workspace_changes, list_dot_workspace_files,
    list_official_dots, navigate_dot_webview, negotiate_dot_cloud_browser_sdp,
    peek_dot_accounts_latest, popout_dot_webview, react_dot_room_message,
    read_dot_workspace_change_detail, read_dot_workspace_file_upload, refresh_dot_account_at,
    reload_dot_webview, resize_dot_webview, save_dot_account_instructions,
    save_dot_artifact_to_workspace, send_dot_room_message, set_dot_automation_enabled,
    stop_dot_room_watch, sync_dot_room, transcribe_dot_audio, update_dot_account,
};
pub use frp_profiles::{
    delete_frp_profile, get_last_workspace_id, get_proxy, list_frp_profiles, save_frp_profile,
    set_last_workspace, set_proxy,
};
pub use global_gateway::{
    check_global_gateway_health, get_gemini_local_bridge_status, get_global_gateway_config,
    get_global_gateway_status, prepare_gemini_local_bridge, restart_global_cloudflare_tunnel,
    set_global_gateway_config,
};
pub use history::list_history_sessions;
pub use lan_peers::{
    cancel_lan_pairing_pin, create_lan_pairing_pin, get_lan_peers_overview, pair_lan_peer,
    probe_lan_peer_address, remove_lan_paired_peer, rename_lan_paired_peer,
    save_lan_federation_settings, scan_lan_peers, set_lan_paired_peer_enabled,
};
pub use logs::read_workspace_logs;
pub use planning::{
    accept_goal_review, accept_plan_review, delete_plan, get_planning_state, reject_goal_review,
    reject_plan_review, reset_planning_state, set_planning_mode,
};
pub use runtime::{
    get_global_mcp_overview, get_runtime_status, restore_runtime_state, start_runtime, stop_runtime,
};
pub use runtime_settings::{
    close_port_tunnel, get_port_tunnel_status, set_port_tunnel_incoming_policy,
    set_port_tunnel_policy,
};
pub use runtime_settings::{
    enable_high_risk_grant, get_global_runtime_settings, get_high_risk_grant,
    revoke_high_risk_grant, set_global_runtime_settings,
};
pub use secrets::{get_shared_secret, regenerate_shared_secret, set_shared_secrets};
pub use software::{
    get_download_config, install_software, list_software, set_download_config, uninstall_software,
};
pub use tool_audit::{
    clear_tool_audit_records, list_tool_audit_records, set_tool_audit_retention_days,
};
pub use ui_memory::{get_webview_memory_sample, recreate_ui_webview};
pub use upstream_mcp::{
    configure_local_harness, delete_upstream_mcp_server, detect_local_harnesses,
    get_upstream_mcp_overview, import_upstream_mcp_candidates, list_upstream_mcp_takeover_backups,
    parse_upstream_mcp_json, preview_upstream_mcp_takeover, restore_upstream_mcp_takeover_backup,
    save_upstream_mcp_server, scan_local_upstream_mcp_clients, set_upstream_mcp_global_settings,
    set_upstream_mcp_server_enabled, set_upstream_mcp_server_mode, sync_all_upstream_mcp_servers,
    test_and_sync_upstream_mcp_server, update_upstream_mcp_disabled_tools,
};
pub use usage::get_service_usage_stats;
pub use window_chrome::{enter_compact_mode, hide_to_tray, quit_app};
pub use workspace::{
    create_session_review_url, create_workspace, create_workspace_review_url, delete_workspace,
    delete_workspace_review, detect_installed_ides, get_workspace_activity_metrics,
    get_workspace_git_summary, issue_workspace_review_url, list_workspace_reviews, list_workspaces,
    open_workspace_directory, open_workspace_in_ide, open_workspace_terminal, update_workspace,
};
