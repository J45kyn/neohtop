import {
  act,
  askToEnd,
  rows,
  attempt,
  fileName,
  highlight,
  question,
  refreshTaskManager,
  searchOnline,
  tab,
  waiting,
  type ProcessRow,
} from "$lib/stores/taskman";
import { get } from "svelte/store";
import { processStore } from "$lib/stores/processes";
import type { MenuItem } from "./ContextMenu.svelte";

const PRIORITIES = [
  "Realtime",
  "High",
  "Above normal",
  "Normal",
  "Below normal",
  "Low",
];

/** Whether the process or anything it started is one Windows cannot run without. */
function treeIsCritical(top: ProcessRow) {
  // (parents come from the main process list, what Windows cannot lose from the Windows rows)
  const critical = new Set(
    get(rows)
      .filter((r) => r.critical)
      .map((r) => r.pid),
  );
  const all = get(processStore).processes;
  const tree: { pid: number; start_time: number }[] = [top];
  for (let i = 0; i < tree.length; i++)
    for (const p of all)
      if (
        p.ppid === tree[i].pid &&
        p.start_time >= tree[i].start_time &&
        !tree.includes(p)
      )
        tree.push(p);
  return tree.some((p) => critical.has(p.pid));
}

/** The right-click menu of a process. `members` are all processes of the app when the whole app was clicked. */
export function processMenu(
  process: ProcessRow,
  members: ProcessRow[],
  place: "processes" | "details",
  chooseAffinity: (process: ProcessRow) => void,
): MenuItem[] {
  const change = (action: string, value?: string) => () =>
    attempt(() => act(process, action, value)).then(refreshTaskManager);
  const name = fileName(process);
  const explorer = name.toLowerCase() === "explorer.exe";
  // An app's window often belongs to another of its processes.
  const window = members.find((m) => m.window);
  const show = (action: string) => () => attempt(() => act(window!, action));
  return [
    ...(window
      ? ([
          { label: "Switch to", run: show("switch_to") },
          { label: "Minimize", run: show("minimize") },
          { label: "Maximize", run: show("maximize") },
          "line",
        ] as MenuItem[])
      : []),
    { label: "End task", danger: true, run: () => askToEnd(members) },
    ...(explorer
      ? [{ label: "Restart", run: change("restart_explorer") }]
      : []),
    {
      label: "End process tree",
      danger: true,
      run: () =>
        question.set({
          title: `End ${process.title} and everything it started?`,
          text: treeIsCritical(process)
            ? "Windows cannot run without one of these processes. Ending them stops the PC with a blue screen, and unsaved work is lost."
            : explorer
              ? "Windows Explorer started most of the programs you have open. All of them would end, and unsaved work is lost."
              : "Every program this process started ends as well. Unsaved work may be lost.",
          button: "End process tree",
          run: () => act(process, "end_tree").then(refreshTaskManager),
        }),
    },
    "line",
    {
      label: "Efficiency mode",
      checked: process.efficiency,
      run: change("efficiency", process.efficiency ? "off" : "on"),
    },
    {
      label: "Set priority",
      items: PRIORITIES.map((priority) => ({
        label: priority,
        checked: process.priority === priority,
        run: change("priority", priority),
      })),
    },
    { label: "Set affinity…", run: () => chooseAffinity(process) },
    { label: "Analyze wait chain", run: () => waiting.set(process) },
    {
      label: "UAC virtualization",
      checked: process.virtualization === "Enabled",
      disabled: !["Enabled", "Disabled"].includes(process.virtualization),
      run: () =>
        question.set({
          title: `Change virtualization for ${process.title}?`,
          text: "Changing this while a program runs can make it misbehave or lose data.",
          button: "Change virtualization",
          run: () =>
            act(
              process,
              "virtualization",
              process.virtualization === "Enabled" ? "off" : "on",
            ).then(refreshTaskManager),
        }),
    },
    { label: "Create memory dump file", run: change("dump") },
    "line",
    {
      label: "Open file location",
      disabled: !process.path,
      run: change("location"),
    },
    {
      label: "Search online",
      run: () => searchOnline(name),
    },
    {
      label: "Properties",
      disabled: !process.path,
      run: change("properties"),
    },
    "line",
    place === "details"
      ? {
          label: "Go to services",
          run: () => {
            highlight.set(process.pid);
            tab.set("services");
          },
        }
      : {
          label: "Go to details",
          run: () => {
            highlight.set(process.pid);
            tab.set("details");
          },
        },
  ];
}
