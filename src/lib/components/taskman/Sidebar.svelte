<script lang="ts">
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { attempt, elevated, tab, type Tab } from "$lib/stores/taskman";
  import {
    Activity,
    Gauge,
    History,
    LayoutGrid,
    List,
    Pin,
    Plus,
    Puzzle,
    Shield,
    Users,
  } from "@lucide/svelte";
  let { onrun, onelevate }: { onrun: () => void; onelevate: () => void } =
    $props();
  const tabs: { id: Tab; label: string; icon: typeof Activity }[] = [
    { id: "processes", label: "Processes", icon: LayoutGrid },
    { id: "performance", label: "Performance", icon: Activity },
    { id: "history", label: "App history", icon: History },
    { id: "startup", label: "Startup apps", icon: Gauge },
    { id: "users", label: "Users", icon: Users },
    { id: "details", label: "Details", icon: List },
    { id: "services", label: "Services", icon: Puzzle },
  ];
  const TOP = "neohtop-on-top";
  let onTop = $state(false);
  const keepOnTop = (on: boolean) =>
    attempt(async () => {
      await invoke("tm_always_on_top", { on });
      onTop = on;
      localStorage.setItem(TOP, on ? "1" : "");
    });
  onMount(() => {
    if (localStorage.getItem(TOP)) void keepOnTop(true);
  });
  const look =
    "flex w-full items-center gap-3 rounded-md px-3 py-2 text-left text-sm hover:bg-muted/60 focus-visible:outline-2 focus-visible:outline-ring";
</script>

<nav
  class="flex w-44 shrink-0 flex-col gap-1 border-r border-border bg-card p-2"
  aria-label="Task Manager tabs"
>
  {#each tabs as { id, label, icon: Icon } (id)}
    <button
      class={`${look} ${$tab === id ? "bg-muted font-medium text-primary" : ""}`}
      aria-current={$tab === id ? "page" : undefined}
      onclick={() => tab.set(id)}
      ><Icon class="size-4 shrink-0" />{label}</button
    >
  {/each}
  <div class="flex-1"></div>
  <button
    class={`${look} ${onTop ? "text-primary" : ""}`}
    aria-pressed={onTop}
    onclick={() => keepOnTop(!onTop)}
    ><Pin class="size-4 shrink-0" />Always on top</button
  >
  <button class={look} onclick={onrun}
    ><Plus class="size-4 shrink-0" />Run new task</button
  >
  {#if $elevated}
    <p class="flex items-center gap-3 px-3 py-2 text-xs text-muted-foreground">
      <Shield class="size-4 shrink-0" />Administrator
    </p>
  {:else}
    <button class={look} onclick={onelevate}
      ><Shield class="size-4 shrink-0" />Restart as administrator</button
    >
  {/if}
</nav>
