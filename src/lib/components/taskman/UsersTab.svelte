<script lang="ts">
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import SortTable from "./SortTable.svelte";
  import type { Column, Row } from "./table";
  import { Button } from "$lib/components/ui/button/index.js";
  import {
    addressee,
    fail,
    question,
    rows,
    type ProcessRow,
  } from "$lib/stores/taskman";

  interface Session {
    id: number;
    user: string;
    status: string;
    current: boolean;
  }
  interface Item {
    name: string;
    status: string;
    cpu: number;
    memory: number;
    disk: number;
    gpu: number;
    session?: Session;
  }
  let sessions = $state<Session[]>([]);
  const load = () =>
    invoke<Session[]>("tm_users").then((s) => (sessions = s), fail);
  onMount(() => {
    void load();
    const timer = setInterval(load, 5000);
    return () => clearInterval(timer);
  });
  const table = $derived(
    sessions.map((session): Row<Item> => {
      const mine = $rows.filter(
        (p) => p.user_name.toLowerCase() === session.user.toLowerCase(),
      );
      const total = (read: (p: ProcessRow) => number) =>
        mine.reduce((sum, p) => sum + read(p), 0);
      return {
        key: `session ${session.id}`,
        item: {
          name: session.user,
          status: session.status,
          session,
          cpu: total((p) => p.cpu_total),
          memory: total((p) => p.memory_private),
          disk: total((p) => p.disk_rate),
          gpu: total((p) => p.gpu_usage),
        },
        children: mine.map((p) => ({
          key: `${p.pid}-${p.start_time}`,
          item: {
            name: p.title,
            status: "",
            cpu: p.cpu_total,
            memory: p.memory_private,
            disk: p.disk_rate,
            gpu: p.gpu_usage,
          },
        })),
      };
    }),
  );
  const columns: Column<Item>[] = [
    { id: "name", label: "User", width: 320, value: (u) => u.name },
    { id: "status", label: "Status", value: (u) => u.status },
    {
      id: "cpu",
      label: "CPU",
      numeric: true,
      value: (u) => u.cpu,
      text: (u) => `${u.cpu.toFixed(1)}%`,
    },
    {
      id: "memory",
      label: "Memory",
      numeric: true,
      value: (u) => u.memory,
      text: (u) => `${(u.memory / 1048576).toFixed(1)} MB`,
    },
    {
      id: "disk",
      label: "Disk",
      numeric: true,
      value: (u) => u.disk,
      text: (u) => `${(u.disk / 1048576).toFixed(1)} MB/s`,
    },
    {
      id: "gpu",
      label: "GPU",
      numeric: true,
      value: (u) => u.gpu,
      text: (u) => `${u.gpu.toFixed(1)}%`,
    },
  ];
  const ask = (session: Session, action: "disconnect" | "sign_out") =>
    question.set({
      title:
        action === "disconnect"
          ? `Disconnect ${session.user}?`
          : `Sign out ${session.user}?`,
      text:
        action === "disconnect"
          ? "The programs keep running, and the screen goes back to the sign-in page."
          : "All programs of this user end, and unsaved work is lost.",
      button: action === "disconnect" ? "Disconnect" : "Sign out",
      run: () =>
        invoke("tm_user_action", { id: session.id, action }).then(load),
    });
</script>

<div class="flex shrink-0 items-center gap-3 border-b border-border px-4 py-2">
  <h2 class="text-sm font-semibold">Users</h2>
</div>
<SortTable
  label="Users"
  {columns}
  rows={table}
  sort={{ id: "cpu", down: true }}
  empty="Reading users…"
  actionsWidth={300}
>
  {#snippet actions(item)}{#if item.session}{@const session = item.session}
      <div class="flex justify-end gap-1">
        <Button size="sm" variant="ghost" onclick={() => addressee.set(session)}
          >Send message</Button
        >
        <Button
          size="sm"
          variant="ghost"
          onclick={() => ask(session, "disconnect")}>Disconnect</Button
        ><Button
          size="sm"
          variant="ghost"
          class="text-destructive"
          onclick={() => ask(session, "sign_out")}>Sign out</Button
        >
      </div>{/if}{/snippet}
</SortTable>
