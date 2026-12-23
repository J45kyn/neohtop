<script lang="ts">
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import SortTable from "./SortTable.svelte";
  import type { Column, Row } from "./table";
  import ContextMenu, { type MenuItem } from "./ContextMenu.svelte";
  import { Button } from "$lib/components/ui/button/index.js";
  import { Input } from "$lib/components/ui/input/index.js";
  import { attempt, fail, highlight, tab } from "$lib/stores/taskman";

  interface Service {
    name: string;
    title: string;
    pid: number | null;
    status: string;
    description: string;
    group: string;
    start: string;
  }
  let services = $state<Service[]>([]);
  let search = $state("");
  let selected = $state<string | null>(null);
  let menu = $state<{ x: number; y: number; items: MenuItem[] } | null>(null);
  const load = () =>
    invoke<Service[]>("tm_services").then((found) => {
      services = found;
      if ($highlight === null) return;
      selected = found.find((s) => s.pid === $highlight)?.name ?? null;
      if (!selected) fail("This process does not run a service.");
      highlight.set(null);
    }, fail);
  onMount(() => {
    void load();
    const timer = setInterval(load, 5000);
    return () => clearInterval(timer);
  });
  const change = (service: Service, action: string) => () =>
    attempt(() =>
      invoke("tm_service_action", { name: service.name, action }),
    ).then(load);
  const shown = $derived(
    services.filter((s) =>
      `${s.name} ${s.title} ${s.description} ${s.pid ?? ""}`
        .toLowerCase()
        .includes(search.trim().toLowerCase()),
    ),
  );
  const columns: Column<Service>[] = [
    { id: "name", label: "Name", width: 230, value: (s) => s.name },
    { id: "pid", label: "PID", numeric: true, width: 80, value: (s) => s.pid },
    { id: "title", label: "Description", width: 300, value: (s) => s.title },
    { id: "status", label: "Status", width: 100, value: (s) => s.status },
    { id: "start", label: "Startup type", width: 140, value: (s) => s.start },
    { id: "group", label: "Group", width: 190, value: (s) => s.group },
    { id: "about", label: "About", width: 420, value: (s) => s.description },
  ];
  function showMenu(event: MouseEvent, row: Row<Service>) {
    const service = row.item;
    const running = service.status === "Running";
    menu = {
      x: event.clientX,
      y: event.clientY,
      items: [
        { label: "Start", disabled: running, run: change(service, "start") },
        { label: "Stop", disabled: !running, run: change(service, "stop") },
        {
          label: "Restart",
          disabled: !running,
          run: change(service, "restart"),
        },
        "line",
        {
          label: "Go to details",
          disabled: service.pid === null,
          run: () => {
            highlight.set(service.pid);
            tab.set("details");
          },
        },
      ],
    };
  }
</script>

<div class="flex shrink-0 items-center gap-3 border-b border-border px-4 py-2">
  <h2 class="text-sm font-semibold">Services</h2>
  <Input
    bind:value={search}
    class="h-8 max-w-80"
    placeholder="Name, description or PID"
    aria-label="Search services"
  />
  <Button
    class="ml-auto"
    size="sm"
    variant="ghost"
    onclick={() =>
      attempt(() =>
        invoke("tm_run", { command: "services.msc", administrator: false }),
      )}>Open Windows Services</Button
  >
</div>
<SortTable
  label="Services"
  {columns}
  rows={shown.map((item) => ({ key: item.name, item }))}
  {selected}
  empty={services.length ? "No matching services" : "Reading services…"}
  onmenu={showMenu}
/>
{#if menu}<ContextMenu {...menu} onclose={() => (menu = null)} />{/if}
