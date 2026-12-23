import { get, writable } from "svelte/store";
import { invoke } from "@tauri-apps/api/core";
import type { Process } from "$lib/types";

export type Tab =
  | "processes"
  | "performance"
  | "history"
  | "startup"
  | "users"
  | "details"
  | "services";

/** What Windows adds to a process; `taskman/processes.rs` fills it in. */
export interface ProcessRow {
  pid: number;
  start_time: number;
  path: string;
  title: string;
  user_name: string;
  architecture: string;
  elevated: boolean | null;
  critical: boolean;
  group: "app" | "background" | "windows";
  owner: number;
  window: string | null;
  responding: boolean;
  cpu_total: number;
  memory_private: number;
  disk_rate: number;
  network_rate: number | null;
  gpu_usage: number;
  gpu_engine: string | null;
  gpu_memory: number;
  threads: number;
  handles: number;
  priority: string | null;
  efficiency: boolean;
  name: string;
  command: string;
  publisher: string;
  package: string;
  dpi_awareness: string;
  dep: string;
  stack_protection: string;
  virtualization: string;
  power: string;
  power_trend: string;
  user_objects: number;
  gdi_objects: number;
  gpu_shared_memory: number;
  suspended: boolean;
  session: number;
  cpu_seconds: number;
  cycles: number;
  working_set: number;
  peak_working_set: number;
  commit: number;
  paged_pool: number;
  nonpaged_pool: number;
  page_faults: number;
  io_reads: number;
  io_writes: number;
  io_other: number;
  io_read_bytes: number;
  io_write_bytes: number;
  io_other_bytes: number;
  /** Changes since the reading before this one. */
  working_set_delta?: number;
  page_faults_delta?: number;
}

export interface Performance {
  cpu: number;
  kernel: number;
  speed: number;
  cores: { name: string; usage: number; kernel: number }[];
  processes: number;
  threads: number;
  handles: number;
  uptime: number;
  memory: {
    total: number;
    in_use: number;
    available: number;
    committed: number;
    commit_limit: number;
    cached: number;
    modified: number;
    free: number;
    paged_pool: number;
    nonpaged_pool: number;
    compressed: number;
  };
  disks: {
    name: string;
    active: number;
    response_ms: number;
    read: number;
    write: number;
  }[];
  networks: { name: string; received: number; sent: number; link: number }[];
  gpus: {
    id: string;
    name: string;
    usage: number;
    engines: Record<string, number>;
    dedicated_used: number;
    dedicated_total: number | null;
    shared_used: number;
    temperature: number | null;
  }[];
}

export interface Hardware {
  cpu: {
    name: string;
    base_mhz: number;
    sockets: number;
    cores: number;
    logical: number;
    l1_kb: number | null;
    l2_kb: number | null;
    l3_kb: number | null;
    virtualization: boolean;
  };
  memory: {
    speed: number | null;
    used_slots: number;
    slots: number | null;
    installed: number | null;
    form: string;
  };
  disks: {
    index: number;
    model: string;
    size: number;
    media: string | null;
    bus: string | null;
  }[];
  networks: {
    description: string;
    name: string;
    medium: string;
    up: boolean;
    ipv4: string;
    ipv6: string;
  }[];
  gpus: { name: string; driver: string; date: string | null }[];
}

/** A question to answer before something that cannot be undone. */
export interface Question {
  title: string;
  text: string;
  button: string;
  run: () => Promise<unknown>;
}

/** About two minutes at the default pace. */
const HISTORY = 60;
const TABS: Tab[] = [
  "processes",
  "performance",
  "history",
  "startup",
  "users",
  "details",
  "services",
];
const isTab = (value: unknown): value is Tab => TABS.includes(value as Tab);

export const tab = writable<Tab>("processes");
export const elevated = writable(true);
export const rows = writable<ProcessRow[]>([]);
export const samples = writable<Performance[]>([]);
export const hardware = writable<Hardware | null>(null);
/** The result of the latest action, shown above the tabs. */
export const notice = writable<{ text: string; error: boolean } | null>(null);
export const question = writable<Question | null>(null);
/** The process whose wait chain is shown. */
export const waiting = writable<ProcessRow | null>(null);
/** The user a message is being written to. */
export const addressee = writable<{ id: number; user: string } | null>(null);
/** A process or service that another tab was asked to show. */
export const highlight = writable<number | null>(null);

export function openTab(value: unknown) {
  if (isTab(value)) tab.set(value);
}

export async function startTaskManager() {
  let saved: string | null = null;
  try {
    saved = localStorage.getItem("neohtop-tab");
  } catch {
    /* Starts on the first tab. */
  }
  openTab(saved);
  openTab(await invoke<string | null>("tm_start_tab"));
  tab.subscribe((value) => {
    try {
      localStorage.setItem("neohtop-tab", value);
    } catch {
      /* Only remembers the tab. */
    }
  });
  elevated.set(await invoke<boolean>("tm_elevated"));
  invoke<Hardware>("tm_hardware").then(hardware.set, fail);
}

export async function readRows() {
  const before = new Map(get(rows).map((r) => [`${r.pid}-${r.start_time}`, r]));
  const list = await invoke<ProcessRow[]>("tm_processes");
  for (const row of list) {
    const old = before.get(`${row.pid}-${row.start_time}`);
    row.working_set_delta = old ? row.working_set - old.working_set : 0;
    row.page_faults_delta = old ? row.page_faults - old.page_faults : 0;
  }
  rows.set(list);
}

let reading: Promise<void> | null = null;
/** One reading at a time, so a slow one cannot arrive after a newer one. */
export function refreshTaskManager(): Promise<void> {
  reading ??= (async () => {
    const current = get(tab);
    try {
      const performance = await invoke<Performance>("tm_performance");
      samples.update((s) => [...s, performance].slice(-HISTORY));
      // Nobody sees a minimized window; only the graphs need to go on.
      if (
        !document.hidden &&
        ["processes", "details", "users"].includes(current)
      )
        await readRows();
    } catch (error) {
      fail(error);
    }
  })().finally(() => (reading = null));
  return reading;
}

export function fail(error: unknown) {
  notice.set({
    text: error instanceof Error ? error.message : String(error),
    error: true,
  });
}

/** Runs an action and shows what came of it. */
export async function attempt(action: () => Promise<unknown>) {
  try {
    const message = await action();
    notice.set(
      typeof message === "string" && message
        ? { text: message, error: false }
        : null,
    );
    return true;
  } catch (error) {
    fail(error);
    return false;
  }
}

export const act = (
  process: Pick<ProcessRow, "pid" | "start_time">,
  action: string,
  value?: string,
) =>
  invoke<string>("tm_process_action", {
    pid: process.pid,
    startTime: process.start_time,
    action,
    value: value ?? null,
  });

/** Windows reuses process ids, so the start time has to match as well. */
export const rowOf = (list: ProcessRow[], process: Process) =>
  list.find(
    (r) => r.pid === process.pid && r.start_time === process.start_time,
  );

/** Fills in the extra columns of the Details tab. */
export function withWindowsDetails(
  processes: Process[],
  list: ProcessRow[],
): Process[] {
  const byPid = new Map(list.map((r) => [r.pid, r]));
  return processes.map((process) => {
    const row = byPid.get(process.pid);
    if (!row || row.start_time !== process.start_time) return process;
    return {
      ...process,
      status: row.suspended ? "Suspended" : process.status,
      session_id: row.session,
      package: row.package,
      publisher: row.publisher,
      cpu_time: row.cpu_seconds,
      cycles: row.cycles,
      working_set: row.working_set,
      peak_working_set: row.peak_working_set,
      working_set_delta: row.working_set_delta ?? 0,
      private_working_set: row.memory_private,
      shared_working_set: Math.max(0, row.working_set - row.memory_private),
      commit: row.commit,
      paged_pool: row.paged_pool,
      nonpaged_pool: row.nonpaged_pool,
      page_faults: row.page_faults,
      page_faults_delta: row.page_faults_delta ?? 0,
      user_objects: row.user_objects,
      gdi_objects: row.gdi_objects,
      io_reads: row.io_reads,
      io_writes: row.io_writes,
      io_other: row.io_other,
      io_read_bytes: row.io_read_bytes,
      io_write_bytes: row.io_write_bytes,
      io_other_bytes: row.io_other_bytes,
      gpu_shared_memory: row.gpu_shared_memory,
      virtualization: row.virtualization,
      dep: row.dep,
      stack_protection: row.stack_protection,
      dpi_awareness: row.dpi_awareness,
      power: row.power,
      power_trend: row.power_trend,
      description: row.title,
      // NeoHtop only gets the account's ID number on Windows.
      user: row.user_name || process.user,
      architecture: row.architecture,
      elevated: row.elevated === null ? "Unknown" : row.elevated ? "Yes" : "No",
      priority: row.priority ?? "Unknown",
      efficiency: row.efficiency ? "On" : "Off",
      threads: row.threads,
      handles: row.handles,
      gpu_engine: row.gpu_engine ?? "",
      gpu_memory: row.gpu_memory,
      path: row.path,
    };
  });
}

/** Opens a web search. Goes through `tm_run`, so the browser does not get NeoHtop's administrator rights. */
export const searchOnline = (words: string) =>
  attempt(() =>
    invoke("tm_run", {
      command: `https://www.google.com/search?q=${encodeURIComponent(words)}`,
      administrator: false,
    }),
  );

export const fileName = (process: ProcessRow) =>
  process.path.split("\\").pop() || process.title;

/** Ends an app: its main process first, then the others shown under it. */
export async function endGroup(members: ProcessRow[]) {
  const owner = members.find((m) => m.owner === m.pid) ?? members[0];
  await act(owner, "end");
  await Promise.allSettled(
    members.filter((m) => m !== owner).map((m) => act(m, "end")),
  );
  // Many end by themselves with the first one, so look at what is left instead of at each answer.
  await readRows();
}

export function askToEnd(members: ProcessRow[]) {
  const main = members.find((m) => m.owner === m.pid) ?? members[0];
  const critical = members.some((m) => m.critical);
  question.set({
    title: `End ${main.title}?`,
    text: critical
      ? "Windows cannot run without this process. Ending it stops the PC with a blue screen, and unsaved work is lost."
      : members.length > 1
        ? `This ends all ${members.length} of its processes. Unsaved work may be lost.`
        : "Unsaved work may be lost.",
    button: "End task",
    run: () => endGroup(members),
  });
}
