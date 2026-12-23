//! Names and sizes of the PC's parts for the Performance tab. They do not change, so Windows is asked once.
use std::{os::windows::process::CommandExt, process::Command, sync::OnceLock};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
// (the first line: -NoProfile still loads modules from the user's Documents, and NeoHtop may run as administrator)
const SCRIPT: &str = r#"
$env:PSModulePath = "$PSHOME\Modules"
$ErrorActionPreference = 'SilentlyContinue'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$cpu = @(Get-CimInstance Win32_Processor)
$sticks = @(Get-CimInstance Win32_PhysicalMemory)
$slots = (Get-CimInstance Win32_PhysicalMemoryArray | Measure-Object MemoryDevices -Sum).Sum
$kinds = @{}
Get-PhysicalDisk | ForEach-Object { $kinds[[string]$_.DeviceId] = @{ media = [string]$_.MediaType; bus = [string]$_.BusType } }
[ordered]@{
  cpu = @{
    name = $cpu[0].Name.Trim(); base_mhz = $cpu[0].MaxClockSpeed; sockets = $cpu.Count
    cores = ($cpu | Measure-Object NumberOfCores -Sum).Sum
    logical = ($cpu | Measure-Object NumberOfLogicalProcessors -Sum).Sum
    l1_kb = (Get-CimInstance Win32_CacheMemory | Where-Object Level -eq 3 | Measure-Object MaxCacheSize -Sum).Sum
    l2_kb = ($cpu | Measure-Object L2CacheSize -Sum).Sum; l3_kb = ($cpu | Measure-Object L3CacheSize -Sum).Sum
    virtualization = [bool]($cpu[0].VirtualizationFirmwareEnabled -or (Get-CimInstance Win32_ComputerSystem).HypervisorPresent)
  }
  memory = @{
    speed = ($sticks | Measure-Object ConfiguredClockSpeed -Minimum).Minimum
    used_slots = $sticks.Count; slots = $slots
    installed = ($sticks | Measure-Object Capacity -Sum).Sum
    form = $(switch ($sticks[0].FormFactor) { 8 { 'DIMM' } 12 { 'SODIMM' } default { '' } })
  }
  disks = @(Get-CimInstance Win32_DiskDrive | ForEach-Object {
    $kind = $kinds[[string]$_.Index]
    @{ index = $_.Index; model = $_.Model; size = $_.Size; media = $kind.media; bus = $kind.bus }
  })
  networks = @(Get-NetAdapter | ForEach-Object {
    $ip = Get-NetIPAddress -InterfaceIndex $_.ifIndex
    @{
      description = $_.InterfaceDescription; name = $_.Name; medium = [string]$_.PhysicalMediaType; up = $_.Status -eq 'Up'
      ipv4 = @($ip | Where-Object AddressFamily -eq 'IPv4').IPAddress -join ', '
      ipv6 = @($ip | Where-Object AddressFamily -eq 'IPv6').IPAddress -join ', '
    }
  })
  gpus = @(Get-CimInstance Win32_VideoController | ForEach-Object {
    @{ name = $_.Name; driver = $_.DriverVersion; date = $(if ($_.DriverDate) { $_.DriverDate.ToString('yyyy-MM-dd') }) }
  })
} | ConvertTo-Json -Depth 5 -Compress
"#;

fn read() -> Result<serde_json::Value, String> {
    let root = super::windows_dir();
    let root = root.display();
    let output = Command::new(format!(
        r"{root}\System32\WindowsPowerShell\v1.0\powershell.exe"
    ))
    .args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
    // PowerShell would load a profiler DLL that any of the user's programs can name in these.
    .env_remove("COR_ENABLE_PROFILING")
    .env_remove("COR_PROFILER")
    .env_remove("COR_PROFILER_PATH")
    .creation_flags(CREATE_NO_WINDOW)
    .output()
    .map_err(|e| e.to_string())?;
    serde_json::from_slice(&output.stdout)
        .map_err(|e| format!("Windows did not describe its hardware: {e}"))
}

#[tauri::command]
pub async fn tm_hardware() -> Result<serde_json::Value, String> {
    static KNOWN: OnceLock<serde_json::Value> = OnceLock::new();
    tauri::async_runtime::spawn_blocking(|| match KNOWN.get() {
        Some(known) => Ok(known.clone()),
        None => read().map(|value| KNOWN.get_or_init(|| value).clone()),
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    #[test]
    fn real_hardware_is_described() {
        let hardware = super::read().unwrap();
        println!("{hardware:#}");
        assert!(hardware["cpu"]["cores"].as_u64().unwrap() > 0);
        assert!(hardware["memory"]["installed"].as_u64().unwrap() > 0);
        assert!(!hardware["disks"].as_array().unwrap().is_empty());
        assert!(!hardware["networks"].as_array().unwrap().is_empty());
    }
}
