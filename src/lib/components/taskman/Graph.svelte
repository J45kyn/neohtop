<script lang="ts">
  /** A line over the last readings, newest on the right. A second line is drawn dashed. */
  let {
    values,
    second = null,
    max = 100,
    length = 60,
    color = "var(--chart-1)",
    label,
    grid = true,
    class: className = "h-12",
  }: {
    values: number[];
    second?: number[] | null;
    max?: number;
    length?: number;
    color?: string;
    label: string;
    grid?: boolean;
    class?: string;
  } = $props();
  const points = (list: number[]) =>
    list
      .map((value, index) => {
        const x = 100 - ((list.length - 1 - index) / (length - 1)) * 100;
        const y = 100 - (Math.min(Math.max(value, 0), max) / (max || 1)) * 100;
        return `${x.toFixed(2)},${y.toFixed(2)}`;
      })
      .join(" ");
  const start = $derived(100 - ((values.length - 1) / (length - 1)) * 100);
</script>

<svg
  class={`block w-full rounded-sm border border-border ${className}`}
  viewBox="0 0 100 100"
  preserveAspectRatio="none"
  role="img"
  aria-label={label}
>
  {#if grid}
    {#each [25, 50, 75] as line}
      <line
        x1="0"
        x2="100"
        y1={line}
        y2={line}
        stroke="var(--border)"
        stroke-width="1"
        vector-effect="non-scaling-stroke"
      />
    {/each}
  {/if}
  {#if values.length > 1}
    <polygon
      points={`${start},100 ${points(values)} 100,100`}
      fill={color}
      fill-opacity="0.15"
    />
    <polyline
      points={points(values)}
      fill="none"
      stroke={color}
      stroke-width="1.5"
      vector-effect="non-scaling-stroke"
    />
    {#if second}<polyline
        points={points(second)}
        fill="none"
        stroke={color}
        stroke-width="1.5"
        stroke-dasharray="4 3"
        vector-effect="non-scaling-stroke"
      />{/if}
  {/if}
</svg>
