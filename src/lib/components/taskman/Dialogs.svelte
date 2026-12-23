<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { Modal } from "$lib/components/modals";
  import { Button } from "$lib/components/ui/button/index.js";
  import { Input } from "$lib/components/ui/input/index.js";
  import { Checkbox } from "$lib/components/ui/checkbox/index.js";
  import * as AlertDialog from "$lib/components/ui/alert-dialog/index.js";
  import {
    act,
    addressee,
    askToEnd,
    attempt,
    question,
    rows,
    waiting,
    type ProcessRow,
  } from "$lib/stores/taskman";
  let {
    run = $bindable(),
    affinity = $bindable(),
  }: { run: boolean; affinity: ProcessRow | null } = $props();

  let command = $state("");
  let administrator = $state(false);
  let busy = $state(false);
  let processors = $state<boolean[]>([]);

  $effect(() => {
    if (!affinity) return;
    const process = affinity;
    processors = [];
    void attempt(async () => {
      // One bit for each processor; BigInt keeps all 64 of them exact.
      const [mine, all] = (await act(process, "affinity"))
        .split(" ")
        .map(BigInt);
      processors = Array.from(
        { length: all.toString(2).length },
        (_, i) => ((mine >> BigInt(i)) & 1n) === 1n,
      );
    }).then((read) => {
      if (!read) affinity = null;
    });
  });
  interface Chain {
    thread: number;
    deadlock: boolean;
    steps: {
      pid: number;
      thread: number;
      process: string;
      through: string;
      running: boolean;
    }[];
  }
  let chains = $state<Chain[] | null>(null);
  $effect(() => {
    const process = $waiting;
    chains = null;
    if (!process) return;
    void attempt(async () => {
      const found = await invoke<Chain[]>("tm_wait_chains", {
        pid: process.pid,
        startTime: process.start_time,
      });
      if ($waiting === process) chains = found;
    }).then((read) => {
      if (!read) waiting.set(null);
    });
  });
  /** What the process waits for last: ending that lets it continue. */
  function endBlocker(chain: Chain) {
    const last = chain.steps.at(-1);
    const row = $rows.find((r) => r.pid === last?.pid);
    if (!row) return;
    waiting.set(null);
    askToEnd([row]);
  }

  let title = $state("");
  let message = $state("");
  async function send(event: SubmitEvent) {
    event.preventDefault();
    const user = $addressee;
    if (!user) return;
    addressee.set(null);
    const sent = await attempt(async () => {
      await invoke("tm_send_message", {
        id: user.id,
        title: title.trim() || "Message",
        message,
      });
      return `Message sent to ${user.user}.`;
    });
    if (sent) title = message = "";
  }
  async function saveAffinity() {
    const process = affinity;
    if (!process) return;
    const mask = processors.reduce(
      (sum, on, i) => (on ? sum | (1n << BigInt(i)) : sum),
      0n,
    );
    affinity = null;
    await attempt(() => act(process, "set_affinity", String(mask)));
  }
  async function start(event: SubmitEvent) {
    event.preventDefault();
    run = false;
    if (await attempt(() => invoke("tm_run", { command, administrator })))
      command = "";
  }
  async function confirm() {
    const asked = $question;
    if (!asked) return;
    busy = true;
    await attempt(async () => {
      await asked.run();
    });
    busy = false;
    question.set(null);
  }
</script>

<AlertDialog.Root
  open={$question !== null}
  onOpenChange={(open) => {
    if (!open && !busy) question.set(null);
  }}
>
  <AlertDialog.Content>
    <AlertDialog.Header>
      <AlertDialog.Title>{$question?.title}</AlertDialog.Title>
      <AlertDialog.Description>{$question?.text}</AlertDialog.Description>
    </AlertDialog.Header>
    <AlertDialog.Footer>
      <AlertDialog.Cancel disabled={busy}>Cancel</AlertDialog.Cancel>
      <Button variant="destructive" disabled={busy} onclick={confirm}
        >{$question?.button}</Button
      >
    </AlertDialog.Footer>
  </AlertDialog.Content>
</AlertDialog.Root>

<Modal
  show={run}
  title="Run new task"
  maxWidth="460px"
  onClose={() => (run = false)}
>
  <form class="space-y-4" onsubmit={start}>
    <p class="text-sm text-muted-foreground">
      Type a program, folder, document or web address to open.
    </p>
    <Input
      bind:value={command}
      aria-label="What to open"
      placeholder="notepad"
    />
    <label class="flex items-center gap-2 text-sm"
      ><Checkbox bind:checked={administrator} />Run with administrator rights</label
    >
    <div class="flex justify-end gap-2">
      <Button variant="ghost" type="button" onclick={() => (run = false)}
        >Cancel</Button
      ><Button type="submit" disabled={!command.trim()}>Run</Button>
    </div>
  </form>
</Modal>

<Modal
  show={affinity !== null}
  title={`Processors for ${affinity?.title ?? ""}`}
  maxWidth="460px"
  onClose={() => (affinity = null)}
>
  <div class="space-y-4">
    <p class="text-sm text-muted-foreground">
      Choose which processors this process may use.
    </p>
    <div class="grid grid-cols-4 gap-2">
      {#each processors as _, index}
        <label class="flex items-center gap-2 text-sm"
          ><Checkbox bind:checked={processors[index]} />CPU {index}</label
        >
      {/each}
    </div>
    <div class="flex justify-between">
      <Button
        variant="ghost"
        onclick={() => (processors = processors.map(() => true))}
        >Select all</Button
      ><Button disabled={!processors.includes(true)} onclick={saveAffinity}
        >Save</Button
      >
    </div>
  </div>
</Modal>

<Modal
  show={$waiting !== null}
  title={`Wait chain of ${$waiting?.title ?? ""}`}
  maxWidth="560px"
  onClose={() => waiting.set(null)}
>
  {#if !chains}
    <p class="text-sm text-muted-foreground">Looking at its threads…</p>
  {:else if !chains.length}
    <p class="text-sm">This process is running normally.</p>
    <p class="mt-1 text-sm text-muted-foreground">
      None of its threads waits for another thread or process.
    </p>
  {:else}
    <div class="max-h-96 space-y-3 overflow-y-auto text-sm">
      {#each chains as chain (chain.thread)}
        <div class="rounded-md border border-border p-3">
          {#if chain.deadlock}<p class="mb-2 font-medium text-destructive">
              These threads wait for each other, so they can never continue.
            </p>{/if}
          {#each chain.steps as step, index}
            <p style:padding-left={`${index * 16}px`}>
              {#if step.through}<span class="text-muted-foreground"
                  >waits for {step.through}:{" "}</span
                >{/if}{step.process || "Unknown"}
              <span class="text-muted-foreground"
                >(PID {step.pid}, thread {step.thread}{step.running
                  ? ", running"
                  : ""})</span
              >
            </p>
          {/each}
          {#if chain.steps.at(-1)?.pid !== $waiting?.pid}<Button
              class="mt-2"
              size="sm"
              variant="outline"
              onclick={() => endBlocker(chain)}
              >End {chain.steps.at(-1)?.process || "that process"}</Button
            >{/if}
        </div>
      {/each}
    </div>
  {/if}
</Modal>

<Modal
  show={$addressee !== null}
  title={`Message to ${$addressee?.user ?? ""}`}
  maxWidth="460px"
  onClose={() => addressee.set(null)}
>
  <form class="space-y-4" onsubmit={send}>
    <Input bind:value={title} aria-label="Title" placeholder="Title" />
    <Input bind:value={message} aria-label="Message" placeholder="Message" />
    <div class="flex justify-end gap-2">
      <Button variant="ghost" type="button" onclick={() => addressee.set(null)}
        >Cancel</Button
      ><Button type="submit" disabled={!message.trim()}>Send</Button>
    </div>
  </form>
</Modal>
