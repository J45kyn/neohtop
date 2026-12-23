<script lang="ts">
  import SortTable from "./SortTable.svelte";
  import type { Column, Row } from "./table";
  import ContextMenu, { type MenuItem } from "./ContextMenu.svelte";
  import { processMenu } from "./process-menu";
  import { ProcessIcon } from "$lib/components/process";
  import { Input } from "$lib/components/ui/input/index.js";
  import { formatBytes } from "$lib/utils";
  import { rows, samples, type ProcessRow } from "$lib/stores/taskman";
  let { onaffinity }: { onaffinity: (process: ProcessRow) => void } = $props();

  let search = $state("");
  let menu = $state<{ x: number; y: number; items: MenuItem[] } | null>(null);
  type Item = ProcessRow & { members: ProcessRow[] };

  const sum = (
    list: ProcessRow[],
    of: "cpu_total" | "memory_private" | "disk_rate" | "gpu_usage",
  ) => list.reduce((total, p) => total + p[of], 0);
  const LEVELS = ["Very low", "Low", "Moderate", "High", "Very high"];
  const strongest = (list: ProcessRow[], of: "power" | "power_trend") =>
    LEVELS[Math.max(...list.map((p) => LEVELS.indexOf(p[of])), 0)];
  const kinds = {
    app: "App",
    background: "Background process",
    windows: "Windows process",
  };
  const table = $derived.by(() => {
    const families = new Map<number, ProcessRow[]>();
    for (const process of $rows) {
      const family = families.get(process.owner);
      if (family) family.push(process);
      else families.set(process.owner, [process]);
    }
    const term = search.trim().toLowerCase();
    const result: Row<Item>[] = [];
    for (const members of families.values()) {
      const main = members.find((m) => m.pid === m.owner) ?? members[0];
      const found =
        !term ||
        members.some((m) =>
          `${m.title} ${m.path} ${m.window ?? ""} ${m.pid}`
            .toLowerCase()
            .includes(term),
        );
      if (!found) continue;
      const key = (p: ProcessRow) => `${p.pid}-${p.start_time}`;
      result.push({
        key: `family ${key(main)}`,
        group: main.group,
        item: {
          ...main,
          members,
          cpu_total: sum(members, "cpu_total"),
          memory_private: sum(members, "memory_private"),
          disk_rate: sum(members, "disk_rate"),
          gpu_usage: sum(members, "gpu_usage"),
          network_rate: members.every((m) => m.network_rate === null)
            ? null
            : members.reduce((total, m) => total + (m.network_rate ?? 0), 0),
          responding: members.every((m) => m.responding),
          efficiency: members.some((m) => m.efficiency),
          suspended: members.every((m) => m.suspended),
          // The level of the whole app is that of its hungriest process.
          power: strongest(members, "power"),
          power_trend: strongest(members, "power_trend"),
        },
        children:
          members.length > 1
            ? members.map((m) => ({
                key: key(m),
                item: { ...m, title: m.window ?? m.title, members: [m] },
              }))
            : undefined,
      });
    }
    return result;
  });
  const now = $derived($samples.at(-1));
  const percent = (value: number) => `${value.toFixed(1)}%`;
  const rate = (value: number | null) =>
    value === null ? "—" : `${(value / 1048576).toFixed(1)} MB/s`;
  const columns = $derived<Column<Item>[]>([
    { id: "name", label: "Name", width: 330, value: (p) => p.title },
    {
      id: "status",
      label: "Status",
      width: 130,
      value: (p) =>
        !p.responding
          ? "Not responding"
          : p.suspended
            ? "Suspended"
            : p.efficiency
              ? "Efficiency mode"
              : "",
    },
    {
      id: "cpu",
      label: "CPU",
      numeric: true,
      width: 90,
      value: (p) => p.cpu_total,
      text: (p) => percent(p.cpu_total),
      heat: (p) => p.cpu_total / 25,
      total: now ? `${now.cpu.toFixed(0)}%` : " ",
    },
    {
      id: "memory",
      label: "Memory",
      numeric: true,
      width: 110,
      value: (p) => p.memory_private,
      text: (p) => `${(p.memory_private / 1048576).toFixed(1)} MB`,
      heat: (p) => p.memory_private / ((now?.memory.total ?? Infinity) / 8),
      total: now
        ? `${((now.memory.in_use / now.memory.total) * 100).toFixed(0)}%`
        : " ",
    },
    {
      id: "disk",
      label: "Disk",
      numeric: true,
      width: 110,
      value: (p) => p.disk_rate,
      text: (p) => rate(p.disk_rate),
      heat: (p) => p.disk_rate / 104857600,
      total: now
        ? `${Math.max(0, ...now.disks.map((d) => d.active)).toFixed(0)}%`
        : " ",
    },
    {
      id: "network",
      label: "Network",
      numeric: true,
      width: 110,
      value: (p) => p.network_rate,
      text: (p) => rate(p.network_rate),
      heat: (p) => (p.network_rate ?? 0) / 10485760,
      total: now
        ? `${formatBytes(now.networks.reduce((t, n) => t + n.received + n.sent, 0))}/s`
        : " ",
    },
    {
      id: "gpu",
      label: "GPU",
      numeric: true,
      width: 90,
      value: (p) => p.gpu_usage,
      text: (p) => percent(p.gpu_usage),
      heat: (p) => p.gpu_usage / 50,
      total: now
        ? `${Math.max(0, ...now.gpus.map((g) => g.usage)).toFixed(0)}%`
        : " ",
    },
    {
      id: "engine",
      label: "GPU engine",
      width: 120,
      value: (p) => p.gpu_engine ?? "",
    },
    {
      id: "pid",
      label: "PID",
      numeric: true,
      width: 80,
      value: (p) => p.pid,
    },
    {
      id: "power",
      label: "Power (estimate)",
      width: 140,
      value: (p) => LEVELS.indexOf(p.power),
      text: (p) => p.power,
      heat: (p) => LEVELS.indexOf(p.power) / 4,
    },
    {
      id: "trend",
      label: "Power trend (estimate)",
      width: 170,
      value: (p) => LEVELS.indexOf(p.power_trend),
      text: (p) => p.power_trend,
      heat: (p) => LEVELS.indexOf(p.power_trend) / 4,
    },
    {
      id: "type",
      label: "Type",
      width: 150,
      optional: true,
      value: (p) => kinds[p.group],
    },
    {
      id: "publisher",
      label: "Publisher",
      width: 190,
      optional: true,
      value: (p) => p.publisher,
    },
    {
      id: "process",
      label: "Process name",
      width: 180,
      optional: true,
      value: (p) => p.name,
    },
    {
      id: "command",
      label: "Command line",
      width: 380,
      optional: true,
      value: (p) => p.command,
    },
  ]);
</script>

<div class="flex shrink-0 items-center gap-3 border-b border-border px-4 py-2">
  <h2 class="text-sm font-semibold">Processes</h2>
  <Input
    bind:value={search}
    class="h-8 max-w-80"
    placeholder="Name, window title, path or PID"
    aria-label="Search processes"
  />
</div>
<SortTable
  label="Processes"
  {columns}
  rows={table}
  sort={{ id: "cpu", down: true }}
  empty={$rows.length ? "No matching processes" : "Reading processes…"}
  groups={[
    { id: "app", label: "Apps" },
    { id: "background", label: "Background processes" },
    { id: "windows", label: "Windows processes" },
  ]}
  onmenu={(event, row) =>
    (menu = {
      x: event.clientX,
      y: event.clientY,
      items: processMenu(row.item, row.item.members, "processes", onaffinity),
    })}
>
  {#snippet icon(process)}<ProcessIcon
      pid={process.pid}
      startTime={process.start_time}
    />{/snippet}
</SortTable>
{#if menu}<ContextMenu {...menu} onclose={() => (menu = null)} />{/if}
