<script lang="ts">
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import SortTable from "./SortTable.svelte";
  import type { Column } from "./table";
  import { Button } from "$lib/components/ui/button/index.js";
  import { formatBytes } from "$lib/utils";
  import { elevated, hardware, question } from "$lib/stores/taskman";
  import { ShieldAlert } from "@lucide/svelte";
  let { onelevate }: { onelevate: () => void } = $props();

  interface App {
    name: string;
    path: string;
    cycles: number;
    received: number;
    sent: number;
  }
  let history = $state<{ apps: App[]; since: number | null } | null>(null);
  let error = $state("");
  let loading = $state(false);
  // Windows' own records are never deleted. NeoHtop only remembers from when on to count.
  const START = "neohtop-history-from";
  function from(): number | null {
    try {
      return Number(localStorage.getItem(START)) || null;
    } catch {
      return null;
    }
  }
  let start = $state(from());
  function countFrom(time: number | null) {
    if (time) localStorage.setItem(START, String(time));
    else localStorage.removeItem(START);
    start = time;
    return load();
  }
  async function load() {
    loading = true;
    error = "";
    try {
      history = await invoke("tm_history", { from: start });
    } catch (e) {
      error = String(e);
    }
    loading = false;
  }
  onMount(() => {
    if ($elevated) void load();
  });
  // Windows stores processor cycles; at the base speed they become time.
  const seconds = (app: App) =>
    $hardware ? app.cycles / ($hardware.cpu.base_mhz * 1e6) : 0;
  const clock = (value: number) =>
    [value / 3600, (value % 3600) / 60, value % 60]
      .map((part) => String(Math.floor(part)).padStart(2, "0"))
      .join(":");
  const columns: Column<App>[] = [
    { id: "name", label: "Name", width: 320, value: (a) => a.name },
    {
      id: "cpu",
      label: "CPU time",
      numeric: true,
      value: seconds,
      text: (a) => clock(seconds(a)),
    },
    {
      id: "network",
      label: "Network",
      numeric: true,
      value: (a) => a.received + a.sent,
      text: (a) => formatBytes(a.received + a.sent),
    },
    {
      id: "received",
      label: "Downloads",
      numeric: true,
      value: (a) => a.received,
      text: (a) => formatBytes(a.received),
    },
    {
      id: "sent",
      label: "Uploads",
      numeric: true,
      value: (a) => a.sent,
      text: (a) => formatBytes(a.sent),
    },
    { id: "path", label: "Path", width: 380, value: (a) => a.path },
  ];
</script>

<div class="flex shrink-0 items-center gap-3 border-b border-border px-4 py-2">
  <h2 class="text-sm font-semibold">App history</h2>
  <p class="text-xs text-muted-foreground">
    {history?.since
      ? `Recorded by Windows since ${new Date(history.since).toLocaleDateString()}`
      : "Processor time and network use that Windows recorded for each app"}
  </p>
  {#if $elevated}{#if start}<Button
        class="ml-auto"
        size="sm"
        variant="ghost"
        disabled={loading}
        onclick={() => countFrom(null)}>Show everything</Button
      >{/if}<Button
      class={start ? "" : "ml-auto"}
      size="sm"
      variant="ghost"
      disabled={loading}
      onclick={() =>
        question.set({
          title: "Delete usage history?",
          text: "The list starts again from zero. Windows keeps its own records, so Show everything brings them back.",
          button: "Delete usage history",
          run: () => countFrom(Date.now()),
        })}>Delete usage history</Button
    ><Button size="sm" variant="ghost" disabled={loading} onclick={load}
      >Refresh</Button
    >{/if}
</div>
{#if !$elevated}
  <div class="m-auto max-w-sm space-y-3 text-center text-sm">
    <ShieldAlert class="mx-auto size-8 text-muted-foreground" />
    <p>Windows shows its app history only to administrators.</p>
    <Button size="sm" onclick={onelevate}>Restart as administrator</Button>
  </div>
{:else if error}
  <div class="m-auto max-w-md space-y-3 text-center text-sm" role="alert">
    <p>{error}</p>
    <Button size="sm" onclick={load}>Try again</Button>
  </div>
{:else}
  <SortTable
    label="App history"
    {columns}
    rows={(history?.apps ?? []).map((item) => ({
      key: `${item.name}|${item.path}`,
      item,
    }))}
    sort={{ id: "cpu", down: true }}
    empty={loading
      ? "Reading Windows' records. This can take a minute…"
      : "Nothing recorded"}
  />
{/if}
