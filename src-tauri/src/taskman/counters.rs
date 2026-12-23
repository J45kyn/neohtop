//! Windows performance counters, read once for every tab. Rates need time between two readings,
//! so a reading younger than a second is shared instead of repeated.
use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};
use windows::{
    core::{HSTRING, PCWSTR},
    Win32::System::Performance::{
        PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
        PdhOpenQueryW, PDH_CSTATUS_NEW_DATA, PDH_CSTATUS_VALID_DATA, PDH_FMT,
        PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA,
    },
};

pub const CPU: &str = r"\Processor Information(*)\% Processor Utility";
pub const CPU_KERNEL: &str = r"\Processor Information(*)\% Privileged Utility";
pub const CPU_SPEED: &str = r"\Processor Information(*)\% Processor Performance";
pub const MODIFIED: &str = r"\Memory\Modified Page List Bytes";
pub const FREE: &str = r"\Memory\Free & Zero Page List Bytes";
pub const DISK_IDLE: &str = r"\PhysicalDisk(*)\% Idle Time";
pub const DISK_RESPONSE: &str = r"\PhysicalDisk(*)\Avg. Disk sec/Transfer";
pub const DISK_READ: &str = r"\PhysicalDisk(*)\Disk Read Bytes/sec";
pub const DISK_WRITE: &str = r"\PhysicalDisk(*)\Disk Write Bytes/sec";
pub const NET_IN: &str = r"\Network Interface(*)\Bytes Received/sec";
pub const NET_OUT: &str = r"\Network Interface(*)\Bytes Sent/sec";
pub const NET_LINK: &str = r"\Network Interface(*)\Current Bandwidth";
pub const GPU_ENGINE: &str = r"\GPU Engine(*)\Utilization Percentage";
pub const GPU_DEDICATED: &str = r"\GPU Adapter Memory(*)\Dedicated Usage";
pub const GPU_SHARED: &str = r"\GPU Adapter Memory(*)\Shared Usage";
pub const GPU_PROCESS: &str = r"\GPU Process Memory(*)\Dedicated Usage";
pub const GPU_PROCESS_SHARED: &str = r"\GPU Process Memory(*)\Shared Usage";
pub const PROCESS_MEMORY: &str = r"\Process V2(*)\Working Set - Private";
pub const PROCESS_THREADS: &str = r"\Process V2(*)\Thread Count";
pub const PROCESS_HANDLES: &str = r"\Process V2(*)\Handle Count";
pub const PROCESS_IO: &str = r"\Process V2(*)\IO Data Bytes/sec";

/// Lets processor use go above 100 percent. From pdh.h; the windows crate leaves it out.
const PDH_FMT_NOCAP100: u32 = 0x8000;

const ALL: [&str; 21] = [
    CPU,
    CPU_KERNEL,
    CPU_SPEED,
    MODIFIED,
    FREE,
    DISK_IDLE,
    DISK_RESPONSE,
    DISK_READ,
    DISK_WRITE,
    NET_IN,
    NET_OUT,
    NET_LINK,
    GPU_ENGINE,
    GPU_DEDICATED,
    GPU_SHARED,
    GPU_PROCESS,
    GPU_PROCESS_SHARED,
    PROCESS_MEMORY,
    PROCESS_THREADS,
    PROCESS_HANDLES,
    PROCESS_IO,
];

#[derive(Default)]
pub struct Reading {
    values: HashMap<&'static str, Vec<(String, f64)>>,
    /// Bytes per second by process. None without administrator rights.
    pub network: Option<HashMap<u32, f64>>,
}
impl Reading {
    pub fn all(&self, counter: &str) -> &[(String, f64)] {
        self.values.get(counter).map_or(&[], Vec::as_slice)
    }
    pub fn one(&self, counter: &str, instance: &str) -> Option<f64> {
        self.all(counter)
            .iter()
            .find(|(name, _)| name == instance)
            .map(|(_, value)| *value)
    }
    /// A counter without instances, such as the memory ones.
    pub fn single(&self, counter: &str) -> f64 {
        self.all(counter).first().map_or(0.0, |(_, value)| *value)
    }
    /// "Process V2" names its instances "name:pid".
    pub fn by_process(&self, counter: &str) -> HashMap<u32, f64> {
        self.all(counter)
            .iter()
            .filter_map(|(name, value)| Some((name.rsplit_once(':')?.1.parse().ok()?, *value)))
            .collect()
    }
}

pub struct Counters {
    query: PDH_HQUERY,
    handles: Vec<(&'static str, PDH_HCOUNTER)>,
    taken: Instant,
    trace: Option<super::nettrace::NetTrace>,
    traffic: HashMap<u32, u64>,
    latest: Arc<Reading>,
}
// The query is only ever used behind the mutex that owns it.
unsafe impl Send for Counters {}

impl Counters {
    pub fn new() -> Result<Self, String> {
        let mut query = PDH_HQUERY::default();
        let status = unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut query) };
        if status != 0 {
            return Err(format!(
                "Windows performance counters are unavailable ({status:#x})"
            ));
        }
        // A counter this PC lacks (no GPU, for example) is left out; the rest still work.
        let handles = ALL
            .iter()
            .filter_map(|path| {
                let mut counter = PDH_HCOUNTER::default();
                let status =
                    unsafe { PdhAddEnglishCounterW(query, &HSTRING::from(*path), 0, &mut counter) };
                (status == 0).then_some((*path, counter))
            })
            .collect();
        unsafe { PdhCollectQueryData(query) };
        std::thread::sleep(Duration::from_millis(400));
        let mut counters = Self {
            query,
            handles,
            taken: Instant::now() - Duration::from_millis(400),
            trace: super::nettrace::NetTrace::start(),
            traffic: HashMap::new(),
            latest: Arc::default(),
        };
        counters.collect();
        Ok(counters)
    }

    pub fn read(&mut self) -> Arc<Reading> {
        if self.taken.elapsed() >= Duration::from_millis(900) {
            self.collect();
        }
        self.latest.clone()
    }

    fn collect(&mut self) {
        let seconds = self.taken.elapsed().as_secs_f64().max(0.1);
        self.taken = Instant::now();
        unsafe { PdhCollectQueryData(self.query) };
        let values = self
            .handles
            .iter()
            .map(|(path, counter)| (*path, values(*counter)))
            .collect();
        let network = self.trace.as_ref().map(|trace| {
            let totals = trace.totals();
            let rates = totals
                .iter()
                .map(|(pid, total)| {
                    let before = self.traffic.get(pid).copied().unwrap_or(0);
                    (*pid, total.saturating_sub(before) as f64 / seconds)
                })
                .collect();
            self.traffic = totals;
            rates
        });
        self.latest = Arc::new(Reading { values, network });
    }
}
impl Drop for Counters {
    fn drop(&mut self) {
        unsafe { PdhCloseQuery(self.query) };
    }
}

fn values(counter: PDH_HCOUNTER) -> Vec<(String, f64)> {
    let format = PDH_FMT(PDH_FMT_DOUBLE.0 | PDH_FMT_NOCAP100);
    let (mut bytes, mut count) = (0u32, 0u32);
    unsafe {
        if PdhGetFormattedCounterArrayW(counter, format, &mut bytes, &mut count, None)
            != PDH_MORE_DATA
        {
            return vec![];
        }
        // Windows stores the names after the items in the same block, so size it in whole items.
        let length = (bytes as usize).div_ceil(size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>());
        let mut items = vec![PDH_FMT_COUNTERVALUE_ITEM_W::default(); length];
        if PdhGetFormattedCounterArrayW(
            counter,
            format,
            &mut bytes,
            &mut count,
            Some(items.as_mut_ptr()),
        ) != 0
        {
            return vec![];
        }
        items[..count as usize]
            .iter()
            .filter(|i| {
                i.FmtValue.CStatus == PDH_CSTATUS_VALID_DATA
                    || i.FmtValue.CStatus == PDH_CSTATUS_NEW_DATA
            })
            .filter_map(|i| Some((i.szName.to_string().ok()?, i.FmtValue.Anonymous.doubleValue)))
            .collect()
    }
}
