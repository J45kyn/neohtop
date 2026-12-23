<script lang="ts" module>
  export type MenuItem =
    | "line"
    | {
        label: string;
        run?: () => unknown;
        items?: MenuItem[];
        checked?: boolean;
        disabled?: boolean;
        danger?: boolean;
      };
</script>

<script lang="ts">
  import { Check, ChevronLeft, ChevronRight } from "@lucide/svelte";
  let {
    x,
    y,
    items,
    onclose,
  }: { x: number; y: number; items: MenuItem[]; onclose: () => void } =
    $props();
  /** A submenu takes the place of the menu, so it never runs off the screen. */
  let inside = $state<MenuItem[] | null>(null);
  let width = $state(0);
  let height = $state(0);
  let menu: HTMLElement;

  $effect(() => {
    inside;
    menu.querySelector<HTMLElement>("button:not(:disabled)")?.focus();
  });
  function key(event: KeyboardEvent) {
    const buttons = [
      ...menu.querySelectorAll<HTMLElement>("button:not(:disabled)"),
    ];
    const index = buttons.indexOf(document.activeElement as HTMLElement);
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (event.key === "Escape" || event.key === "Tab") onclose();
    else if (event.key === "ArrowLeft" && inside) inside = null;
    else if (step)
      buttons[(index + step + buttons.length) % buttons.length]?.focus();
    else return;
    event.preventDefault();
    event.stopPropagation();
  }
</script>

<svelte:window
  onpointerdown={(event) => {
    if (!menu.contains(event.target as Node)) onclose();
  }}
  onblur={onclose}
  onresize={onclose}
/>
<div
  bind:this={menu}
  bind:offsetWidth={width}
  bind:offsetHeight={height}
  role="menu"
  tabindex="-1"
  class="fixed z-50 min-w-56 rounded-md border border-border bg-popover p-1 text-sm text-popover-foreground shadow-lg outline-none"
  style:left={`${Math.max(4, Math.min(x, window.innerWidth - width - 4))}px`}
  style:top={`${Math.max(4, Math.min(y, window.innerHeight - height - 4))}px`}
  onkeydown={key}
>
  {#if inside}
    <button
      class="flex w-full items-center gap-2 rounded-sm px-2 py-1.5 text-left text-muted-foreground outline-none focus:bg-accent hover:bg-accent"
      role="menuitem"
      onclick={() => (inside = null)}><ChevronLeft class="size-4" />Back</button
    >
  {/if}
  {#each inside ?? items as item}
    {#if item === "line"}<div class="my-1 h-px bg-border"></div>
    {:else}
      <button
        class={`flex w-full items-center gap-2 rounded-sm px-2 py-1.5 text-left outline-none focus:bg-accent hover:bg-accent disabled:opacity-40 ${item.danger ? "text-destructive" : ""}`}
        role={item.checked === undefined ? "menuitem" : "menuitemcheckbox"}
        aria-checked={item.checked}
        aria-haspopup={item.items ? "menu" : undefined}
        disabled={item.disabled}
        onclick={() => {
          if (item.items) inside = item.items;
          else {
            onclose();
            item.run?.();
          }
        }}
      >
        <Check class={`size-4 ${item.checked ? "" : "invisible"}`} />
        <span class="flex-1">{item.label}</span>
        {#if item.items}<ChevronRight class="size-4" />{/if}
      </button>
    {/if}
  {/each}
</div>
