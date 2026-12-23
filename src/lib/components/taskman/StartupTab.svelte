<script lang="ts">
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import SortTable from "./SortTable.svelte";
  import type { Column } from "./table";
  import ContextMenu, { type MenuItem } from "./ContextMenu.svelte";
  import { Button } from "$lib/components/ui/button/index.js";
  import { attempt, elevated, fail, searchOnline } from "$lib/stores/taskman";

  interface Entry {
    key: string;
    source: string;
    name: string;
    command: string;
    enabled: boolean;
    needs_admin: boolean;
    publisher: string;
    impact: string | null;
  }
  let bios = $state<number | null>(null);
  let menu = $state<{ x: number; y: number; items: MenuItem[] } | null>(null);
  let entries = $state<Entry[]>([]);
  const load = () =>
    invoke<Entry[]>("tm_startup").then((e) => (entries = e), fail);
  onMount(() => {
    void load();
    invoke<number | null>("tm_bios_time").then((s) => (bios = s), fail);
  });
  const toggle = (entry: Entry) =>
    attempt(() =>
      invoke("tm_set_startup", {
        source: entry.source,
        key: entry.key,
        enabled: !entry.enabled,
      }),
    ).then(load);
  const items = (entry: Entry): MenuItem[] => {
    const start = (action: string) => () =>
      attempt(() =>
        invoke("tm_startup_action", {
          source: entry.source,
          key: entry.key,
          action,
        }),
      );
    const hidden = entry.source === "store_app";
    return [
      {
        label: entry.enabled ? "Disable" : "Enable",
        disabled: entry.needs_admin && !$elevated,
        run: () => toggle(entry),
      },
      "line",
      {
        label: "Open file location",
        disabled: hidden,
        run: start("location"),
      },
      {
        label: "Search online",
        run: () => searchOnline(`${entry.name} startup`),
      },
      { label: "Properties", disabled: hidden, run: start("properties") },
    ];
  };
  const IMPACTS = ["None", "Not measured", "Low", "Medium", "High"];
  const sources: Record<string, string> = {
    user_run: "Registry (you)",
    machine_run: "Registry (all users)",
    machine_run32: "Registry (all users, 32-bit)",
    user_folder: "Startup folder (you)",
    machine_folder: "Startup folder (all users)",
    store_app: "Store app",
  };
  const columns: Column<Entry>[] = [
    { id: "name", label: "Name", width: 280, value: (e) => e.name },
    {
      id: "status",
      label: "Status",
      width: 100,
      value: (e) => (e.enabled ? "Enabled" : "Disabled"),
    },
    {
      id: "publisher",
      label: "Publisher",
      width: 190,
      value: (e) => e.publisher,
    },
    {
      id: "impact",
      label: "Startup impact",
      width: 160,
      value: (e) => (e.impact ? IMPACTS.indexOf(e.impact) : null),
      text: (e) => e.impact ?? "Needs administrator",
    },
    {
      id: "source",
      label: "Starts from",
      width: 190,
      value: (e) => sources[e.source] ?? e.source,
    },
    { id: "command", label: "Command", width: 420, value: (e) => e.command },
  ];
</script>

<div class="flex shrink-0 items-center gap-3 border-b border-border px-4 py-2">
  <h2 class="text-sm font-semibold">Startup apps</h2>
  <p class="text-xs text-muted-foreground">
    {entries.filter((e) => e.enabled).length} of {entries.length} start with Windows
  </p>
  {#if bios !== null}<p class="ml-auto text-xs text-muted-foreground">
      Last BIOS time: {bios.toFixed(1)} seconds
    </p>{/if}
</div>
<SortTable
  label="Startup apps"
  {columns}
  rows={entries.map((item) => ({ key: `${item.source} ${item.key}`, item }))}
  sort={{ id: "status", down: true }}
  empty="No startup apps"
  onmenu={(event, row) =>
    (menu = { x: event.clientX, y: event.clientY, items: items(row.item) })}
>
  {#snippet actions(entry)}<Button
      size="sm"
      variant="outline"
      disabled={entry.needs_admin && !$elevated}
      title={entry.needs_admin && !$elevated
        ? "Needs administrator rights"
        : undefined}
      onclick={() => toggle(entry)}
      >{entry.enabled ? "Disable" : "Enable"}</Button
    >{/snippet}
</SortTable>
{#if menu}<ContextMenu {...menu} onclose={() => (menu = null)} />{/if}
