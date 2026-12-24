import { ui, type Preferences } from './i18n.svelte';
import { invoke } from '@tauri-apps/api/core';
export type Project = { id: string; name: string; roots: string[] };
export type Chat = {
  current_task?: string;
  id: string;
  title: string;
  messages: { role: string; tag: string; text: string; ts: number; task: string }[];
  private: boolean;
};
export type Task = {
  chat: string;
  bound?: { inspect: boolean };
  id: string;
  session: string;
  run_id: string;
  legacy: boolean;
  computer: boolean;
  checkpoint: string;
  title: string;
  name: string;
  model: string;
  effort: string;
  root: string;
  ts: number;
  prompts: string[];
  result: string;
  progress: string[];
  stage: string;
  status: string;
  partial: string;
  usage: number;
  window: number;
  approval: [string, string] | null;
  write: boolean;
  read_only: boolean;
  lookup: object | null;
};
export type Snapshot = {
  wakeLabel?: string | null;
  windowLabel?: string | null;
  preferences?: Preferences;
  data: {
    active: string;
    chats: Chat[];
    tasks: Task[];
    aliases: Record<string, string>;
    memories: { id: string; scope: string; text: string; ts: number }[];
  };
  projects: Project[];
  phase: string;
  preview: string;
  ready: boolean;
  profiles: string[];
  profile: string | null;
  connecting: boolean;
  error: string;
  models: { label: string; model: string; effort: string }[];
  cliVersion: string;
};
export const api = <T = unknown>(op: string, args: Record<string, unknown> = {}) =>
  invoke<T>('api', { op, args });
export const win = (action: string) => invoke('window_action', { action });
export const labels: Record<string, string> = {
  queued: '已排队',
  running: '执行中',
  waiting: '等待批准',
  done: '本轮结束',
  question: '等你回复',
  stopping: '正在停止',
  stopped: '已停止',
  unknown: '待核对',
  failed: '出错了',
  idle: '历史会话',
};
export const busy = (t: Task) => ['queued', 'running', 'waiting', 'stopping'].includes(t.status);
export const date = (n: number) =>
  new Date(n).toLocaleString(ui.locale, {
    month: 'numeric',
    day: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
  });
