<script lang="ts">
  import { getVersion } from "@tauri-apps/api/app";
  import { onMount } from "svelte";
  import { themeStore } from "$lib/stores/theme";
  import { ASCII_ART, APP_INFO } from "$lib/constants";
  import { Button } from "$lib/components/ui/button/index.js";
  import { Badge } from "$lib/components/ui/badge/index.js";
  import { ExternalLink } from "@lucide/svelte";
  let version = "";
  onMount(() => {
    themeStore.init();
    void getVersion()
      .then((next) => (version = next))
      .catch(() => {
        /* Desktop version metadata is not available in a browser. */
      });
  });
</script>

<div class="h-screen space-y-5 overflow-y-auto bg-background p-6">
  <div class="flex items-center gap-3">
    <img src="/32x32.png" alt="" class="size-10" />
    <div>
      <h2 class="font-semibold">NeoHtop {version ? `v${version}` : ""}</h2>
      <p class="mt-1 text-xs text-muted-foreground">
        {APP_INFO.name} · by {APP_INFO.developer}
      </p>
    </div>
    <Badge variant="secondary" class="ml-auto font-normal">Open source</Badge>
  </div>
  <pre
    class="overflow-x-auto rounded-md border border-border bg-background p-3 font-mono text-[8px] leading-tight text-primary">{ASCII_ART}</pre>
  <div class="space-y-2 text-xs">
    <div class="flex justify-between">
      <span class="text-muted-foreground">Stack</span><span
        >{APP_INFO.stack.join(" · ")}</span
      >
    </div>
    <Button
      variant="link"
      size="sm"
      class="h-auto p-0 text-xs"
      href={APP_INFO.github}
      target="_blank"
      rel="noopener noreferrer"
      >Source on GitHub<ExternalLink class="size-3" /></Button
    >
  </div>
</div>
