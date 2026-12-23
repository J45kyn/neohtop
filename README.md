# NeoHtop (with Task Manager tabs)

Modified build of [Abdenasser/neohtop](https://github.com/Abdenasser/neohtop) (MIT, Copyright (c) 2024 Abdenasser), a Tauri + Svelte system monitor. This version adds Windows Task Manager style tabs (`src-tauri/src/taskman/`, `src/lib/components/taskman/`) and a Windows build script (`build-windows.ps1`). All credit for the original app goes to Abdenasser and the upstream contributors; third-party licenses are in `licenses/`. Not an official release; the website, privacy text and analytics settings in this tree are upstream's and refer to the upstream project.

---
Unofficial fork of NeoHtop by Abdenasser (MIT, https://github.com/Abdenasser/neohtop). Adds Windows Task Manager style tabs. Source only: build it yourself.

Tabs: Processes, Performance, App history, Startup apps, Users, Details, Services.

<div align="center">
  <img src="app-icon.png" alt="NeoHtop ghost" width="96" />
  <h1>NeoHtop</h1>
  <p><strong>Your system. In plain sight.</strong></p>
  <p>A modern, open-source system monitor for macOS, Linux and Windows.<br />Explore processes, understand your graphics card, and keep your whole machine in view.</p>

  <p><a href="CHANGELOG.md">Whatâ€™s new</a> Â· <a href="docs/screenshots/README.md">Screenshots</a> Â· <a href="docs/usage.md">Desktop guide</a></p>
</div>

<img src="docs/assets/neohtop-desktop.png" alt="NeoHtop in Catppuccin, captured with macOS: CPU, memory and GPU charts, storage, network and processes" width="1280" />

<p align="center"><sub>Catppuccin, front and center. 23 more themes when you want a change. Free, local, and open source.</sub></p>

## Meet NeoHtop 1.3

A fresh desktop experience with more to exploreâ€”from the process holding a port to the GPU doing the work.

- **Go beyond a flat process list.** Expand process families, see their combined CPU and RAM, and keep matching children in context while you search.
- **See your graphics card.** GPU utilization, memory and driver-reported diagnostics sit alongside CPU, RAM, storage, system and network readings.
- **Keep the essentials in your menu bar.** A compact companion shows live resources and your busiest processes. Jump straight into an inspector without hunting through the table.
- **Put a name to the process.** Native app icons when the system can provide them; the familiar ghost when it canâ€™t.
- **Find what owns a port.** Type `:3000` or `port:443`. Socket scans run only when you need them.
- **Keep the themes you love.** All **24 themes**, rebuilt around consistent shadcn-svelte controls, readable tokens, and a searchable gallery.

[Read the complete v1.3.0 changelog â†’](CHANGELOG.md)

<table>
  <tr>
    <td width="50%"><img src="docs/screenshots/cpu-details.jpg" alt="CPU details with a utilization chart and per-core activity" /><br /><strong>Go deeper from every resource card.</strong><br /><sub>CPU cores, memory breakdowns, graphics adapters, mounted volumes, system identity and network interfaces.</sub></td>
    <td width="50%"><img src="docs/screenshots/themes.jpg" alt="Appearance settings showing the light and dark theme gallery" /><br /><strong>Your setup, your atmosphere.</strong><br /><sub>Dark, light, colorful, retro and accessible palettes. The same theme follows you across app windows.</sub></td>
  </tr>
</table>

## A whole monitor in your menu bar.

<table>
  <tr>
    <td width="40%"><img src="docs/screenshots/menubar-overview-system.png" alt="The NeoHtop ghost in the macOS menu bar with its live overview open" width="400" /></td>
    <td><h3>Open. Check. Carry on.</h3><p>Your essential readings, without bringing the full app forward.</p><ul><li>CPU, memory, GPU, network and free storage.</li><li>Your five busiest processes, with native icons.</li><li>One click from a process to its inspector.</li><li>Shared pause, sampling interval and theme.</li><li>Optional monitoring after closing the main window.</li></ul><p><a href="docs/usage.md#menu-bar-companion">Explore the companion â†’</a></p><sub>Real macOS system capture. Also available through the system tray on supported desktops.</sub></td>
  </tr>
</table>

## Less hunting. More understanding.

| What youâ€™re looking for           | Where to start                                                                |
| --------------------------------- | ----------------------------------------------------------------------------- |
| A process eating CPU or RAM       | Sort the table, filter by usage, pin it, or open its inspector.               |
| What belongs to an app            | Switch to **Tree** and expand its process family.                             |
| The server holding your dev port  | Search **`:3000`** or **`port:443`**. A bare number still finds a PID.        |
| GPU load and memory               | Open **Graphics** from the GPU card; select an adapter on multi-GPU machines. |
| A sudden resource spike           | Inspect the CPU, memory, GPU or network chart with the pointer or keyboard.   |
| Traffic on a particular interface | Open **Network**, search interfaces, or include inactive ones.                |
| A quick check between tasks       | Open the ghost in the **menu bar/system tray**.                               |
| Your preferred monitoring pace    | Open **Settings â†’ General** and choose a refresh interval.                    |

The charts keep roughly two minutes of history in memory. Pause, inspect and resume from the app bar or companion; both windows share the same sample and monitoring state.

## A few details worth knowing

<details>
<summary><strong>Search, filters and process families</strong></summary>

Search names, commands and PIDs. Commas match any term; regular expressions work too: `node, python`, `d$`, or `^kernel`. Use **Filters** to combine CPU, GPU engine activity, RAM, runtime and status conditions. Clear active conditions in one action.

Tree mode keeps parent context around matches and pages whole families together. Family CPU can exceed 100% across cores; summed resident RAM can double-count shared pages. List mode keeps individual process readings. **View** controls columns, and the bottom bar controls page size.

</details>

<details>
<summary><strong>GPU support depends on your platform and driver</strong></summary>

| Platform | Driver sources                                                                  |
| -------- | ------------------------------------------------------------------------------- |
| macOS    | IORegistry utilization and available Apple silicon shared-memory/core data.     |
| Linux    | AMD amdgpu sysfs and NVIDIA NVML; DRM inventory for other adapters.             |
| Windows  | NVIDIA NVML; DXGI inventory and reported dedicated capacity for other adapters. |

Temperature, power, clock and other counters appear only where exposed. Unsupported or unreadable values stay unavailable. Shared GPU memory on Apple silicon is already part of system RAM.

Optional **GPU %** process columns and filters use **Linux DRM engine accounting**. They need a baseline and can exceed 100% across engines; they are different from the deviceâ€™s normalized utilization. Collection runs only when the column or filter is enabled. Socket visibility also depends on OS permissions; the app does not request elevation automatically.

</details>

<details>
<summary><strong>Settings, shortcuts and the menu-bar companion</strong></summary>

- **âŒ˜F / Ctrl+F:** focus process search.
- **âŒ˜, / Ctrl+,:** open Settings. General holds refresh/tray behavior; Appearance holds themes.
- **Escape:** clear search when focused, or dismiss an open detail sheet.
- **Chart arrow keys:** inspect recorded samples.

The companion shows CPU, RAM, GPU, network, free storage and the five busiest processes. Select a process to inspect it in the main app. It stops polling while hidden. On some Linux desktops, use the tray menuâ€™s **Show overview** command or the app-bar button.

Closing the main window quits by default. Enable **Keep running when the window closes** to continue from the tray. Closing Settings/About leaves monitoring running; **Quit NeoHtop** always exits. Preferences save automatically and migrate from existing local settings.

</details>

## Build with us

NeoHtop is built with **Rust + Tauri + Svelte**, with **shadcn-svelte + Tailwind CSS** for shared controls and all 24 original themes. Native process icons use platform providers, with Lucide for interface controls.

```sh
git clone <this repository>
cd <repository folder>
npm ci
npm run tauri dev
```

Use **Node.js 22**, **Rust 1.88+**, and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your OS.

[Development and release guide](.github/DEVELOPMENT.md) Â· [Contributing](.github/CONTRIBUTING.md) Â· [Report a bug](https://github.com/Abdenasser/neohtop/issues) Â· [Migration notes](SHADCN_MIGRATION.md)

## Prefer your terminal?

Meet [**NeoHtop CLI**](https://github.com/Abdenasser/neohtop-cli), the separate Go/Charm companion with process trees, CPU sparklines, memory bars, filters and themes.

[Desktop vs CLI â†’](docs/desktop-vs-cli.md)

## Free today. Open source at the core.

This release is the free, MIT-licensed desktop app. No account or cloud subscription is required. **NeoHtop Pro is postponed** and is not available to buy or install; no launch date or pricing is announced.

[The story behind NeoHtop](https://www.abdenasser.com/2024/11/06/oh-boy-neohtop/) Â· [MIT License](LICENSE)

## Privacy and analytics

Builds from source send no desktop events unless `NEOHTOP_ANALYTICS_ENDPOINT` is set at build time. Process names, search text, commands, paths and system readings are never part of those events.

