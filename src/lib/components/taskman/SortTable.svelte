<script lang="ts" generics="T">
  import type { Snippet } from "svelte";
  import { SvelteSet } from "svelte/reactivity";
  import * as Table from "$lib/components/ui/table/index.js";
  import { Button } from "$lib/components/ui/button/index.js";
  import {
    ArrowDown,
    ArrowUp,
    ChevronDown,
    ChevronRight,
  } from "@lucide/svelte";
  import type { Column, Row } from "./table";
  import ContextMenu, { type MenuItem } from "./ContextMenu.svelte";

  let {
    label,
    columns: all,
    rows,
    groups = [],
    sort = { id: all[0].id, down: false },
    empty = "Nothing to show",
    selected = null,
    icon,
    actions,
    actionsWidth = 120,
    onmenu,
  }: {
    label: string;
    columns: Column<T>[];
    rows: Row<T>[];
    groups?: { id: string; label: string }[];
    sort?: { id: string; down: boolean };
    empty?: string;
    selected?: string | null;
    icon?: Snippet<[T]>;
    actions?: Snippet<[T]>;
    actionsWidth?: number;
    onmenu?: (event: MouseEvent, row: Row<T>) => void;
  } = $props();

  /** Columns switched away from how they start, remembered for each table. */
  // svelte-ignore state_referenced_locally (A table keeps its name.)
  const memory = `neohtop-columns-${label}`;
  function remembered(): string[] {
    try {
      return JSON.parse(localStorage.getItem(memory) ?? "[]");
    } catch {
      return [];
    }
  }
  const switched = new SvelteSet<string>(remembered());
  const shown = (c: Column<T>) => !!c.optional === switched.has(c.id);
  const columns = $derived(all.filter((c, i) => i === 0 || shown(c)));
  let chooser = $state<{ x: number; y: number } | null>(null);
  const choices = $derived(
    all.slice(1).map(
      (c): MenuItem => ({
        label: c.label,
        checked: shown(c),
        run: () => {
          toggle(switched, c.id);
          try {
            localStorage.setItem(memory, JSON.stringify([...switched]));
          } catch {
            /* Only remembers the choice. */
          }
        },
      }),
    ),
  );

  // svelte-ignore state_referenced_locally (Only the starting order comes from outside.)
  let order = $state(sort);
  const open = new SvelteSet<string>();
  const closed = new SvelteSet<string>();

  const column = $derived(columns.find((c) => c.id === order.id) ?? columns[0]);
  function sorted(list: Row<T>[]): Row<T>[] {
    const sign = order.down ? -1 : 1;
    return [...list].sort((a, b) => {
      const [x, y] = [column.value(a.item), column.value(b.item)];
      if (x === y) return a.key.localeCompare(b.key);
      // Unknown values stay at the end in both directions.
      if (x === null) return 1;
      if (y === null) return -1;
      return typeof x === "string"
        ? sign * x.localeCompare(String(y), undefined, { numeric: true })
        : sign * (Number(x) - Number(y));
    });
  }
  type Line =
    | { kind: "group"; id: string; label: string; count: number }
    | { kind: "row"; row: Row<T>; depth: number };
  const lines = $derived.by(() => {
    const result: Line[] = [];
    const add = (list: Row<T>[]) => {
      for (const row of sorted(list)) {
        result.push({ kind: "row", row, depth: 0 });
        if (open.has(row.key) && row.children)
          for (const child of sorted(row.children))
            result.push({ kind: "row", row: child, depth: 1 });
      }
    };
    if (!groups.length) add(rows);
    for (const group of groups) {
      const members = rows.filter((r) => r.group === group.id);
      if (!members.length) continue;
      result.push({ kind: "group", ...group, count: members.length });
      if (!closed.has(group.id)) add(members);
    }
    return result;
  });
  const toggle = (set: SvelteSet<string>, key: string) =>
    set.has(key) ? set.delete(key) : set.add(key);
  const pick = (c: Column<T>) =>
    (order =
      order.id === c.id
        ? { id: c.id, down: !order.down }
        : { id: c.id, down: !!c.numeric });

  let region: HTMLElement;
  $effect(() => {
    if (selected !== null)
      region
        .querySelector(`[data-key="${CSS.escape(selected)}"]`)
        ?.scrollIntoView({ block: "center" });
  });
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex (The labeled scroll region supports keyboard scrolling.) -->
<div
  bind:this={region}
  class="process-table-region focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring"
  role="region"
  aria-label={label}
  tabindex="0"
>
  <Table.Root
    style={`width:max(100%,${columns.reduce((sum, c) => sum + (c.width ?? 110), actions ? actionsWidth : 0)}px)`}
  >
    <Table.Header>
      <Table.Row
        class="hover:bg-transparent"
        title="Right-click to choose columns"
        oncontextmenu={(event: MouseEvent) => {
          event.preventDefault();
          chooser = { x: event.clientX, y: event.clientY };
        }}
      >
        {#each columns as c, index (c.id)}
          <Table.Head
            class={`${c.numeric ? "text-right" : ""} ${index === 0 ? "pl-4" : ""}`}
            style={`width:${c.width ?? 110}px;height:${columns.some((x) => x.total) ? 52 : 40}px`}
            aria-sort={order.id !== c.id
              ? "none"
              : order.down
                ? "descending"
                : "ascending"}
          >
            <Button
              variant="ghost"
              size="sm"
              class={`h-auto max-w-full flex-col gap-0 px-1 py-1 text-xs ${c.numeric ? "items-end" : "items-start"} ${order.id === c.id ? "text-primary" : "text-muted-foreground"}`}
              title={`Sort by ${c.label}`}
              onclick={() => pick(c)}
            >
              {#if c.total}<span
                  class="font-mono text-sm font-semibold text-foreground"
                  >{c.total}</span
                >{/if}
              <span class="flex items-center gap-1"
                >{c.label}{#if order.id === c.id}{#if order.down}<ArrowDown
                      class="size-3"
                    />{:else}<ArrowUp class="size-3" />{/if}{/if}</span
              >
            </Button>
          </Table.Head>
        {/each}
        {#if actions}<Table.Head style={`width:${actionsWidth}px`}
            ><span class="sr-only">Actions</span></Table.Head
          >{/if}
      </Table.Row>
    </Table.Header>
    <Table.Body>
      {#each lines as line (line.kind === "group" ? `group ${line.id}` : line.row.key)}
        {#if line.kind === "group"}
          <Table.Row class="hover:bg-transparent">
            <Table.Cell
              colspan={columns.length + (actions ? 1 : 0)}
              class="pt-4 pl-2"
            >
              <button
                class="flex items-center gap-1 text-sm font-semibold"
                aria-expanded={!closed.has(line.id)}
                onclick={() => toggle(closed, line.id)}
              >
                {#if closed.has(line.id)}<ChevronRight
                    class="size-4"
                  />{:else}<ChevronDown class="size-4" />{/if}
                {line.label}
                <span class="font-normal text-muted-foreground"
                  >({line.count})</span
                >
              </button>
            </Table.Cell>
          </Table.Row>
        {:else}
          <Table.Row
            data-key={line.row.key}
            tabindex={onmenu ? 0 : undefined}
            data-state={selected === line.row.key ? "selected" : undefined}
            oncontextmenu={(event: MouseEvent) => {
              if (!onmenu) return;
              event.preventDefault();
              onmenu(event, line.row);
            }}
          >
            {#each columns as c, index (c.id)}
              {@const text = c.text
                ? c.text(line.row.item)
                : String(c.value(line.row.item) ?? "")}
              <Table.Cell
                class={c.numeric ? "text-right font-mono text-xs" : ""}
                style={c.heat
                  ? `background:color-mix(in srgb, var(--primary) ${Math.round(Math.min(1, Math.max(0, c.heat(line.row.item))) * 45)}%, transparent)`
                  : undefined}
              >
                {#if index === 0}
                  <div
                    class="flex min-w-0 items-center gap-2"
                    style:padding-left={`${line.depth * 24}px`}
                  >
                    {#if line.row.children?.length}
                      <Button
                        variant="ghost"
                        size="icon-xs"
                        aria-label={`${open.has(line.row.key) ? "Collapse" : "Expand"} ${text}`}
                        aria-expanded={open.has(line.row.key)}
                        onclick={() => toggle(open, line.row.key)}
                        >{#if open.has(line.row.key)}<ChevronDown
                          />{:else}<ChevronRight />{/if}</Button
                      >
                    {:else}<span class="w-6 shrink-0"></span>{/if}
                    {@render icon?.(line.row.item)}
                    <span class="truncate" title={text}>{text}</span>
                    {#if line.row.children?.length}<span
                        class="text-xs text-muted-foreground"
                        >({line.row.children.length})</span
                      >{/if}
                  </div>
                {:else}<div class="truncate" title={text}>{text}</div>{/if}
              </Table.Cell>
            {/each}
            {#if actions}<Table.Cell class="text-right"
                >{@render actions(line.row.item)}</Table.Cell
              >{/if}
          </Table.Row>
        {/if}
      {:else}
        <Table.Row
          ><Table.Cell
            colspan={columns.length + (actions ? 1 : 0)}
            class="h-40 text-center text-muted-foreground">{empty}</Table.Cell
          ></Table.Row
        >
      {/each}
    </Table.Body>
  </Table.Root>
</div>
{#if chooser}<ContextMenu
    {...chooser}
    items={choices}
    onclose={() => (chooser = null)}
  />{/if}
