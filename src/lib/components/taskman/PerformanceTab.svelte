<script lang="ts">
  import Graph from "./Graph.svelte";
  import { Button } from "$lib/components/ui/button/index.js";
  import { formatBytes, formatUptime } from "$lib/utils";
  import {
    attempt,
    hardware,
    samples,
    type Performance,
  } from "$lib/stores/taskman";
  import { invoke } from "@tauri-apps/api/core";

  let selected = $state("cpu");
  let everyCore = $state(false);

  const now = $derived($samples.at(-1));
  const over = (read: (p: Performance) => number) => $samples.map(read);
  const gigabytes = (bytes: number) => `${(bytes / 1073741824).toFixed(1)} GB`;
  const cache = (kb: number | null | undefined) =>
    !kb ? "Unknown" : kb >= 1024 ? `${(kb / 1024).toFixed(1)} MB` : `${kb} KB`;
  const bits = (bytes: number) => {
    const value = bytes * 8;
    return value >= 1e9
      ? `${(value / 1e9).toFixed(1)} Gbps`
      : value >= 1e6
        ? `${(value / 1e6).toFixed(1)} Mbps`
        : `${(value / 1e3).toFixed(0)} Kbps`;
  };
  /** The top of a graph: the next round number, so small traffic is still visible. */
  const ceiling = (values: number[], least: number) => {
    const top = Math.max(least, ...values);
    const step = 10 ** Math.floor(Math.log10(top));
    return Math.ceil(top / step) * step;
  };
  /** The counters replace characters that they reserve in a network card's name. */
  const counterName = (name: string) =>
    name
      .replace(/\(/g, "[")
      .replace(/\)/g, "]")
      .replace(/[#/\\]/g, "_");

  const networks = $derived(
    (now?.networks ?? [])
      .map((n) => ({
        ...n,
        card: $hardware?.networks.find(
          (h) => counterName(h.description) === n.name,
        ),
      }))
      .filter((n) => n.card?.up && n.link > 0),
  );
  const network = (p: Performance, name: string) =>
    p.networks.find((n) => n.name === name);
  const speed = (p: Performance) =>
    $hardware
      ? `${((($hardware.cpu.base_mhz / 1000) * p.speed) / 100).toFixed(2)} GHz`
      : "";
  const modelOf = (name: string) =>
    $hardware?.disks.find((d) => String(d.index) === name.split(" ")[0]);

  interface Device {
    id: string;
    name: string;
    detail: string;
    values: number[];
    max: number;
    color: string;
  }
  const devices = $derived.by((): Device[] => {
    if (!now) return [];
    return [
      {
        id: "cpu",
        name: "CPU",
        detail: `${now.cpu.toFixed(0)}%  ${speed(now)}`,
        values: over((p) => p.cpu),
        max: 100,
        color: "var(--chart-1)",
      },
      {
        id: "memory",
        name: "Memory",
        detail: `${gigabytes(now.memory.in_use)} / ${gigabytes(now.memory.total)} (${((now.memory.in_use / now.memory.total) * 100).toFixed(0)}%)`,
        values: over((p) => (p.memory.in_use / p.memory.total) * 100),
        max: 100,
        color: "var(--chart-3)",
      },
      ...now.disks.map((d) => ({
        id: `disk ${d.name}`,
        name: `Disk ${d.name}`,
        detail: `${modelOf(d.name)?.media ?? ""}  ${d.active.toFixed(0)}%`,
        values: over(
          (p) => p.disks.find((x) => x.name === d.name)?.active ?? 0,
        ),
        max: 100,
        color: "var(--chart-5)",
      })),
      ...networks.map((n) => {
        const values = over((p) => {
          const at = network(p, n.name);
          return at ? at.received + at.sent : 0;
        });
        return {
          id: `network ${n.name}`,
          name: n.card?.name ?? n.name,
          detail: `S: ${bits(n.sent)}  R: ${bits(n.received)}`,
          values,
          max: ceiling(values, 12500),
          color: "var(--chart-4)",
        };
      }),
      ...now.gpus.map((g, index) => ({
        id: `gpu ${g.id}`,
        name: `GPU ${index}`,
        detail: `${g.usage.toFixed(0)}%${g.temperature === null ? "" : ` (${g.temperature.toFixed(0)} °C)`}  ${g.name}`,
        values: over((p) => p.gpus.find((x) => x.id === g.id)?.usage ?? 0),
        max: 100,
        color: "var(--chart-2)",
      })),
    ];
  });
  const disk = $derived(now?.disks.find((d) => selected === `disk ${d.name}`));
  const card = $derived(networks.find((n) => selected === `network ${n.name}`));
  const gpu = $derived(now?.gpus.find((g) => selected === `gpu ${g.id}`));
  const driver = $derived($hardware?.gpus.find((g) => g.name === gpu?.name));
  /** Always the four parts that Task Manager starts with, and any other that was busy. */
  const engines = $derived.by(() => {
    if (!gpu) return [];
    const usual = ["3D", "Copy", "VideoEncode", "VideoDecode"];
    const id = gpu.id;
    const busy = (kind: string) =>
      $samples.some(
        (p) => (p.gpus.find((g) => g.id === id)?.engines[kind] ?? 0) > 0.5,
      );
    return Object.keys(gpu.engines).filter(
      (kind) => usual.includes(kind) || busy(kind),
    );
  });
  const memory = $derived.by((): [string, number, number][] => {
    if (!now) return [];
    const m = now.memory;
    const standby = Math.max(0, m.total - m.in_use - m.modified - m.free);
    return [
      ["In use", m.in_use, 55],
      ["Modified", m.modified, 35],
      ["Standby", standby, 18],
      ["Free", m.free, 0],
    ];
  });
</script>

{#snippet facts(list: [string, string][])}
  <dl
    class="grid grid-cols-[repeat(auto-fill,minmax(170px,1fr))] gap-x-6 gap-y-3"
  >
    {#each list as [name, value]}
      <div class="min-w-0">
        <dt class="text-xs text-muted-foreground">{name}</dt>
        <dd class="text-base break-words">{value}</dd>
      </div>
    {/each}
  </dl>
{/snippet}
{#snippet title(name: string, model: string)}
  <header class="flex items-baseline justify-between gap-6">
    <h2 class="shrink-0 text-2xl font-semibold">{name}</h2>
    <p class="truncate text-sm text-muted-foreground" title={model}>{model}</p>
  </header>
{/snippet}
{#snippet scale(left: string, right: string)}
  <div class="mb-1 flex justify-between text-xs text-muted-foreground">
    <span>{left}</span><span>{right}</span>
  </div>
{/snippet}

{#if !now}
  <p class="m-auto text-sm text-muted-foreground">Reading performance…</p>
{:else}
  <div class="flex min-h-0 flex-1">
    <nav
      class="w-64 shrink-0 overflow-y-auto border-r border-border p-2"
      aria-label="Devices"
    >
      {#each devices as device (device.id)}
        <button
          class={`mb-1 flex w-full items-center gap-3 rounded-md p-2 text-left hover:bg-muted/60 ${selected === device.id ? "bg-muted" : ""}`}
          aria-current={selected === device.id}
          onclick={() => (selected = device.id)}
        >
          <span class="w-16 shrink-0"
            ><Graph
              class="h-10"
              values={device.values}
              max={device.max}
              color={device.color}
              grid={false}
              label={`${device.name} graph`}
            /></span
          >
          <span class="min-w-0">
            <span class="block truncate text-sm font-medium" title={device.name}
              >{device.name}</span
            >
            <span
              class="block truncate text-xs text-muted-foreground"
              title={device.detail}>{device.detail}</span
            >
          </span>
        </button>
      {/each}
      <div class="mt-2 flex flex-col gap-1 border-t border-border pt-2">
        <Button
          size="sm"
          variant="ghost"
          class="justify-start"
          onclick={() =>
            attempt(async () => {
              await navigator.clipboard.writeText(
                devices.map((d) => `${d.name}\t${d.detail}`).join("\n"),
              );
              return "Copied the performance summary.";
            })}>Copy summary</Button
        ><Button
          size="sm"
          variant="ghost"
          class="justify-start"
          onclick={() =>
            attempt(() =>
              invoke("tm_run", { command: "resmon.exe", administrator: true }),
            )}>Open Resource Monitor</Button
        >
      </div>
    </nav>
    <section class="min-w-0 flex-1 space-y-5 overflow-y-auto p-5">
      {#if selected === "memory"}
        {@const m = now.memory}
        {@const part = $hardware?.memory}
        {@render title("Memory", gigabytes(part?.installed ?? m.total))}
        <div>
          {@render scale("In use", gigabytes(m.total))}
          <Graph
            class="h-56"
            color="var(--chart-3)"
            values={over((p) => p.memory.in_use)}
            max={m.total}
            label="Memory in use"
          />
        </div>
        <div>
          {@render scale("Memory composition", "")}
          <div class="flex h-8 overflow-hidden rounded-sm border border-border">
            {#each memory as [name, size, strength]}
              <div
                class="border-r border-border last:border-0"
                style={`width:${(size / m.total) * 100}%;background:color-mix(in srgb, var(--chart-3) ${strength}%, transparent)`}
                title={`${name}: ${gigabytes(size)}`}
              ></div>
            {/each}
          </div>
        </div>
        {@render facts([
          [
            "In use (compressed)",
            `${gigabytes(m.in_use)} (${formatBytes(m.compressed)})`,
          ],
          ["Available", gigabytes(m.available)],
          [
            "Committed",
            `${gigabytes(m.committed)} / ${gigabytes(m.commit_limit)}`,
          ],
          ["Cached", gigabytes(m.cached)],
          ["Paged pool", gigabytes(m.paged_pool)],
          ["Non-paged pool", gigabytes(m.nonpaged_pool)],
          ["Speed", part?.speed ? `${part.speed} MT/s` : "Unknown"],
          ["Slots used", `${part?.used_slots ?? "?"} of ${part?.slots ?? "?"}`],
          ["Form factor", part?.form || "Unknown"],
          [
            "Hardware reserved",
            part?.installed ? formatBytes(part.installed - m.total) : "Unknown",
          ],
        ])}
      {:else if disk}
        {@const model = modelOf(disk.name)}
        {@const transfer = over((p) => {
          const at = p.disks.find((d) => d.name === disk.name);
          return at ? at.read + at.write : 0;
        })}
        {@const top = ceiling(transfer, 102400)}
        {@render title(`Disk ${disk.name}`, model?.model ?? "")}
        <div>
          {@render scale("Active time", "100%")}
          <Graph
            class="h-48"
            color="var(--chart-5)"
            values={over(
              (p) => p.disks.find((d) => d.name === disk.name)?.active ?? 0,
            )}
            label="Disk active time"
          />
        </div>
        <div>
          {@render scale("Disk transfer rate", `${formatBytes(top)}/s`)}
          <Graph
            class="h-24"
            color="var(--chart-5)"
            values={transfer}
            max={top}
            label="Disk transfer rate"
          />
        </div>
        {@render facts([
          ["Active time", `${disk.active.toFixed(0)}%`],
          ["Average response time", `${disk.response_ms.toFixed(1)} ms`],
          ["Read speed", `${formatBytes(disk.read)}/s`],
          ["Write speed", `${formatBytes(disk.write)}/s`],
          ["Capacity", model ? gigabytes(model.size) : "Unknown"],
          ["System disk", disk.name.includes("C:") ? "Yes" : "No"],
          [
            "Type",
            [model?.media, model?.bus && `(${model.bus})`]
              .filter(Boolean)
              .join(" ") || "Unknown",
          ],
        ])}
      {:else if card}
        {@const received = over((p) => network(p, card.name)?.received ?? 0)}
        {@const sent = over((p) => network(p, card.name)?.sent ?? 0)}
        {@const top = ceiling([...received, ...sent], 12500)}
        {@const medium = card.card?.medium ?? ""}
        {@render title(
          card.card?.name ?? card.name,
          card.card?.description ?? "",
        )}
        <div>
          {@render scale("Throughput (dashed: sent)", bits(top))}
          <Graph
            class="h-64"
            color="var(--chart-4)"
            values={received}
            second={sent}
            max={top}
            label="Network throughput"
          />
        </div>
        {@render facts([
          ["Send", bits(card.sent)],
          ["Receive", bits(card.received)],
          ["Adapter name", card.card?.name ?? ""],
          [
            "Connection type",
            medium === "802.3"
              ? "Ethernet"
              : medium.includes("802.11")
                ? "Wi-Fi"
                : medium,
          ],
          ["Link speed", bits(card.link / 8)],
          ["IPv4 address", card.card?.ipv4 || "None"],
          ["IPv6 address", card.card?.ipv6 || "None"],
        ])}
      {:else if gpu}
        {@const id = gpu.id}
        {@render title(
          devices.find((d) => d.id === selected)?.name ?? "GPU",
          gpu.name,
        )}
        <div class="grid grid-cols-2 gap-4">
          {#each engines as kind (kind)}
            <div>
              {@render scale(
                kind.replace(/([a-z])([A-Z])/g, "$1 $2").replaceAll("_", " "),
                `${(gpu.engines[kind] ?? 0).toFixed(0)}%`,
              )}
              <Graph
                class="h-28"
                color="var(--chart-2)"
                values={over(
                  (p) => p.gpus.find((g) => g.id === id)?.engines[kind] ?? 0,
                )}
                label={`${kind} use`}
              />
            </div>
          {/each}
        </div>
        {#if gpu.dedicated_total}
          <div>
            {@render scale(
              "Dedicated GPU memory",
              gigabytes(gpu.dedicated_total),
            )}
            <Graph
              class="h-20"
              color="var(--chart-2)"
              values={over(
                (p) => p.gpus.find((g) => g.id === id)?.dedicated_used ?? 0,
              )}
              max={gpu.dedicated_total}
              label="Dedicated GPU memory"
            />
          </div>
        {/if}
        {@render facts([
          ["Utilization", `${gpu.usage.toFixed(0)}%`],
          [
            "Dedicated GPU memory",
            `${gigabytes(gpu.dedicated_used)}${gpu.dedicated_total ? ` / ${gigabytes(gpu.dedicated_total)}` : ""}`,
          ],
          ["Shared GPU memory", gigabytes(gpu.shared_used)],
          [
            "GPU temperature",
            gpu.temperature === null
              ? "Not reported"
              : `${gpu.temperature.toFixed(0)} °C`,
          ],
          ["Driver version", driver?.driver ?? "Unknown"],
          ["Driver date", driver?.date ?? "Unknown"],
        ])}
      {:else}
        {@const cpu = $hardware?.cpu}
        {@render title("CPU", cpu?.name ?? "")}
        <div>
          <div class="mb-2 flex gap-2">
            <Button
              size="sm"
              variant={everyCore ? "ghost" : "secondary"}
              aria-pressed={!everyCore}
              onclick={() => (everyCore = false)}>Overall</Button
            ><Button
              size="sm"
              variant={everyCore ? "secondary" : "ghost"}
              aria-pressed={everyCore}
              onclick={() => (everyCore = true)}>Logical processors</Button
            >
          </div>
          {@render scale(
            "% utilization (dashed: used by Windows itself)",
            "100%",
          )}
          {#if everyCore}
            <div class="grid grid-cols-4 gap-2">
              {#each now.cores as core, index (core.name)}
                <div title={`Processor ${index}: ${core.usage.toFixed(0)}%`}>
                  <Graph
                    class="h-20"
                    values={over((p) => p.cores[index]?.usage ?? 0)}
                    second={over((p) => p.cores[index]?.kernel ?? 0)}
                    label={`Processor ${index}`}
                  />
                </div>
              {/each}
            </div>
          {:else}
            <Graph
              class="h-64"
              values={over((p) => p.cpu)}
              second={over((p) => p.kernel)}
              label="Processor use"
            />
          {/if}
        </div>
        {@render facts([
          ["Utilization", `${now.cpu.toFixed(0)}%`],
          ["Speed", speed(now)],
          ["Processes", now.processes.toLocaleString()],
          ["Threads", now.threads.toLocaleString()],
          ["Handles", now.handles.toLocaleString()],
          ["Up time", formatUptime(now.uptime)],
          ["Base speed", cpu ? `${(cpu.base_mhz / 1000).toFixed(2)} GHz` : ""],
          ["Sockets", String(cpu?.sockets ?? "")],
          ["Cores", String(cpu?.cores ?? "")],
          ["Logical processors", String(cpu?.logical ?? "")],
          [
            "Virtualization",
            cpu ? (cpu.virtualization ? "Enabled" : "Disabled") : "",
          ],
          ["L1 cache", cache(cpu?.l1_kb)],
          ["L2 cache", cache(cpu?.l2_kb)],
          ["L3 cache", cache(cpu?.l3_kb)],
        ])}
      {/if}
    </section>
  </div>
{/if}
