/** Stable column widths let the standard desktop layout fit and keep
 * long optional fields readable through deliberate horizontal scrolling. */
const widths = {
  name: 250,
  pid: 75,
  ppid: 85,
  session_id: 85,
  status: 100,
  user: 65,
  cpu_usage: 95,
  memory_usage: 110,
  virtual_memory: 105,
  disk_usage: 145,
  run_time: 130,
  start_time: 180,
  architecture: 110,
  elevated: 95,
  priority: 125,
  efficiency: 135,
  threads: 90,
  handles: 95,
  gpu_engine: 125,
  gpu_memory: 185,
  publisher: 200,
  package: 240,
  cpu_time: 110,
  cycles: 170,
  working_set: 120,
  peak_working_set: 150,
  working_set_delta: 165,
  private_working_set: 165,
  shared_working_set: 165,
  commit: 120,
  paged_pool: 115,
  nonpaged_pool: 140,
  page_faults: 120,
  page_faults_delta: 155,
  user_objects: 120,
  gdi_objects: 115,
  io_reads: 110,
  io_writes: 110,
  io_other: 110,
  io_read_bytes: 135,
  io_write_bytes: 135,
  io_other_bytes: 135,
  gpu_shared_memory: 160,
  virtualization: 155,
  dep: 200,
  stack_protection: 205,
  dpi_awareness: 130,
  power: 180,
  power_trend: 210,
};
/** @param {string} id @param {boolean} tree */
export function columnWidth(id, tree = false) {
  return id === "name" && tree
    ? 340
    : (widths[/** @type {keyof typeof widths} */ (id)] ?? 220);
}
/** @param {{id:string,visible:boolean}[]} columns @param {boolean} tree */
export function tableWidth(columns, tree = false) {
  return (
    112 +
    columns
      .filter((c) => c.visible)
      .reduce((sum, c) => sum + columnWidth(c.id, tree), 0)
  );
}
