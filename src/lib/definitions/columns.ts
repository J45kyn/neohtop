import type { Column } from "$lib/types";
import { formatMemorySize } from "$lib/utils";

export let column_definitions: Column[] = [
  { id: "name", label: "Process Name", visible: true, required: true },
  { id: "pid", label: "PID", visible: true, required: false },
  {
    id: "status",
    label: "Status",
    visible: true,
  },
  { id: "user", label: "User", visible: true },
  {
    id: "cpu_usage",
    label: "CPU %",
    visible: true,
    format: (v) => v.toFixed(1) + "%",
  },
  {
    id: "gpu_usage",
    label: "GPU %",
    visible: false,
    format: (v) => (v == null ? "—" : `${v.toFixed(1)}%`),
  },
  {
    id: "memory_usage",
    label: "RAM",
    visible: true,
    format: (v) => (v / (1024 * 1024)).toFixed(1) + " MB",
  },
  {
    id: "virtual_memory",
    label: "VIRT",
    visible: true,
    format: (v) => formatMemorySize(v),
  },
  {
    id: "disk_usage",
    label: "Disk I/O (R/W)",
    visible: true,
    format: (v) => {
      const readMB = (v[0] / (1024 * 1024)).toFixed(1);
      const writeMB = (v[1] / (1024 * 1024)).toFixed(1);
      return `${readMB}/${writeMB} MB`;
    },
  },
  { id: "ppid", label: "Parent PID", visible: false },
  { id: "root", label: "Root", visible: false },
  { id: "command", label: "Command", visible: false },
  { id: "environ", label: "Environment Variables", visible: false },
  { id: "session_id", label: "Session ID", visible: false },
  {
    id: "start_time",
    label: "Start Time",
    visible: false,
    format: (v) => new Date(v * 1000).toLocaleString(), // v is the time where the process was started (in seconds) from epoch
  },
  {
    id: "run_time",
    label: "Run Time",
    visible: true,
    format: (v) => {
      const seconds = v; // v is the time the process has been running in seconds
      const hours = Math.floor(seconds / 3600);
      const minutes = Math.floor((seconds % 3600) / 60);
      const remainingSeconds = seconds % 60;
      return `${hours}h ${minutes}m ${remainingSeconds}s`; // Format as HH:MM:SS
    },
  },
  { id: "description", label: "Description", visible: true },
  { id: "architecture", label: "Architecture", visible: false },
  { id: "elevated", label: "Elevated", visible: false },
  { id: "priority", label: "Base priority", visible: false },
  { id: "efficiency", label: "Efficiency mode", visible: false },
  { id: "threads", label: "Threads", visible: false },
  { id: "handles", label: "Handles", visible: false },
  { id: "gpu_engine", label: "GPU engine", visible: false },
  {
    id: "gpu_memory",
    label: "Dedicated GPU memory",
    visible: false,
    format: (v) => (v == null ? "—" : `${(v / 1048576).toFixed(1)} MB`),
  },
  { id: "path", label: "Image path", visible: false },
  { id: "publisher", label: "Publisher", visible: false },
  { id: "package", label: "Package name", visible: false },
  {
    id: "cpu_time",
    label: "CPU time",
    visible: false,
    format: (v) =>
      v == null
        ? "—"
        : [v / 3600, (v % 3600) / 60, v % 60]
            .map((part) => String(Math.floor(part)).padStart(2, "0"))
            .join(":"),
  },
  {
    id: "cycles",
    label: "Cycles",
    visible: false,
    format: (v) => (v == null ? "—" : v.toLocaleString()),
  },
  {
    id: "working_set",
    label: "Working set",
    visible: false,
    format: (v) => (v == null ? "—" : `${(v / 1048576).toFixed(1)} MB`),
  },
  {
    id: "peak_working_set",
    label: "Peak working set",
    visible: false,
    format: (v) => (v == null ? "—" : `${(v / 1048576).toFixed(1)} MB`),
  },
  {
    id: "working_set_delta",
    label: "Working set change",
    visible: false,
    format: (v) => (v == null ? "—" : `${(v / 1048576).toFixed(1)} MB`),
  },
  {
    id: "private_working_set",
    label: "Private working set",
    visible: false,
    format: (v) => (v == null ? "—" : `${(v / 1048576).toFixed(1)} MB`),
  },
  {
    id: "shared_working_set",
    label: "Shared working set",
    visible: false,
    format: (v) => (v == null ? "—" : `${(v / 1048576).toFixed(1)} MB`),
  },
  {
    id: "commit",
    label: "Commit size",
    visible: false,
    format: (v) => (v == null ? "—" : `${(v / 1048576).toFixed(1)} MB`),
  },
  {
    id: "paged_pool",
    label: "Paged pool",
    visible: false,
    format: (v) => (v == null ? "—" : `${(v / 1048576).toFixed(1)} MB`),
  },
  {
    id: "nonpaged_pool",
    label: "Non-paged pool",
    visible: false,
    format: (v) => (v == null ? "—" : `${(v / 1048576).toFixed(1)} MB`),
  },
  {
    id: "page_faults",
    label: "Page faults",
    visible: false,
    format: (v) => (v == null ? "—" : v.toLocaleString()),
  },
  {
    id: "page_faults_delta",
    label: "Page fault change",
    visible: false,
    format: (v) => (v == null ? "—" : v.toLocaleString()),
  },
  {
    id: "user_objects",
    label: "User objects",
    visible: false,
    format: (v) => (v == null ? "—" : v.toLocaleString()),
  },
  {
    id: "gdi_objects",
    label: "GDI objects",
    visible: false,
    format: (v) => (v == null ? "—" : v.toLocaleString()),
  },
  {
    id: "io_reads",
    label: "I/O reads",
    visible: false,
    format: (v) => (v == null ? "—" : v.toLocaleString()),
  },
  {
    id: "io_writes",
    label: "I/O writes",
    visible: false,
    format: (v) => (v == null ? "—" : v.toLocaleString()),
  },
  {
    id: "io_other",
    label: "I/O other",
    visible: false,
    format: (v) => (v == null ? "—" : v.toLocaleString()),
  },
  {
    id: "io_read_bytes",
    label: "I/O read bytes",
    visible: false,
    format: (v) => (v == null ? "—" : `${(v / 1048576).toFixed(1)} MB`),
  },
  {
    id: "io_write_bytes",
    label: "I/O write bytes",
    visible: false,
    format: (v) => (v == null ? "—" : `${(v / 1048576).toFixed(1)} MB`),
  },
  {
    id: "io_other_bytes",
    label: "I/O other bytes",
    visible: false,
    format: (v) => (v == null ? "—" : `${(v / 1048576).toFixed(1)} MB`),
  },
  {
    id: "gpu_shared_memory",
    label: "Shared GPU memory",
    visible: false,
    format: (v) => (v == null ? "—" : `${(v / 1048576).toFixed(1)} MB`),
  },
  { id: "virtualization", label: "UAC virtualization", visible: false },
  { id: "dep", label: "Data execution prevention", visible: false },
  {
    id: "stack_protection",
    label: "Hardware stack protection",
    visible: false,
  },
  { id: "dpi_awareness", label: "DPI awareness", visible: false },
  { id: "power", label: "Power usage (estimate)", visible: false },
  { id: "power_trend", label: "Power usage trend (estimate)", visible: false },
];
