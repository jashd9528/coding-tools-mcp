import { invoke } from "@tauri-apps/api/core";

export type CuaPermissionPreset = "observe_only" | "bounded_apps" | "standard";

export interface CuaDriverPolicyConfig {
  enabled: boolean;
  preset: CuaPermissionPreset;
  allowedApps: string[];
  allowDesktopDisplay: boolean;
  allowClipboardText: boolean;
  grantExistingProfile: boolean;
  expiresAfter: string;
  exposeMode: "proxy" | "direct" | string;
}

export interface CuaRunningAppItem {
  name: string;
  executable: string;
  title: string;
  pid: number;
}

export interface CuaDriverStatusView {
  installed: boolean;
  binaryPath: string | null;
  version: string | null;
  manifestPath: string;
  policy: CuaDriverPolicyConfig;
  upstreamRegistered: boolean;
  upstreamEnabled: boolean;
  upstreamConnected: boolean;
  upstreamToolCount: number;
  upstreamLastError: string | null;
}

export const getCuaDriverStatus = () =>
  invoke<CuaDriverStatusView>("get_cua_driver_status");

export const installCuaDriver = () =>
  invoke<CuaDriverStatusView>("install_cua_driver");

export const listCuaRunningApps = () =>
  invoke<CuaRunningAppItem[]>("list_cua_running_apps");

export const applyCuaDriverPolicy = (policy: CuaDriverPolicyConfig) =>
  invoke<CuaDriverStatusView>("apply_cua_driver_policy", { policy });

export const emergencyStopCuaDriver = () =>
  invoke<CuaDriverStatusView>("emergency_stop_cua_driver");
