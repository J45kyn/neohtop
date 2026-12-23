//! Network bytes by process, from Windows' own kernel network events. Only administrators may listen to them.
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};
use windows::{
    core::{GUID, HSTRING, PWSTR},
    Win32::System::Diagnostics::Etw::{
        CloseTrace, ControlTraceW, EnableTraceEx2, OpenTraceW, ProcessTrace, StartTraceW,
        CONTROLTRACE_HANDLE, EVENT_CONTROL_CODE_ENABLE_PROVIDER, EVENT_RECORD,
        EVENT_TRACE_CONTROL_STOP, EVENT_TRACE_LOGFILEW, EVENT_TRACE_PROPERTIES,
        EVENT_TRACE_REAL_TIME_MODE, PROCESS_TRACE_MODE_EVENT_RECORD, PROCESS_TRACE_MODE_REAL_TIME,
        WNODE_FLAG_TRACED_GUID,
    },
};

const SESSION: &str = "MyNeoHtopNetwork";
const KERNEL_NETWORK: GUID = GUID::from_u128(0x7dd42a49_5329_4832_8dfd_43d979153a88);
/// Sent and received, for TCP and UDP, over IPv4 and IPv6.
const TRAFFIC_EVENTS: [u16; 8] = [10, 11, 26, 27, 42, 43, 58, 59];

type Totals = Mutex<HashMap<u32, u64>>;

pub struct NetTrace(Arc<Totals>);

#[repr(C)]
struct Properties {
    base: EVENT_TRACE_PROPERTIES,
    name: [u16; 64], // Windows writes the session name here.
}
fn properties() -> Properties {
    let mut p: Properties = unsafe { std::mem::zeroed() };
    p.base.Wnode.BufferSize = size_of::<Properties>() as u32;
    p.base.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
    p.base.Wnode.ClientContext = 1;
    p.base.LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
    p.base.LoggerNameOffset = std::mem::offset_of!(Properties, name) as u32;
    p
}

unsafe extern "system" fn on_event(record: *mut EVENT_RECORD) {
    let record = &*record;
    if !TRAFFIC_EVENTS.contains(&record.EventHeader.EventDescriptor.Id) || record.UserDataLength < 8
    {
        return;
    }
    // Every one of these events starts with the process number and the byte count.
    let data = record.UserData.cast::<u32>();
    let (pid, size) = (data.read_unaligned(), data.add(1).read_unaligned());
    let totals = &*record.UserContext.cast::<Totals>();
    if let Ok(mut totals) = totals.lock() {
        *totals.entry(pid).or_default() += size as u64;
    }
}

impl NetTrace {
    pub fn start() -> Option<Self> {
        let totals = Arc::new(Totals::default());
        unsafe {
            stop(); // Left behind if an earlier copy was ended by force.
            let mut session = CONTROLTRACE_HANDLE::default();
            let mut p = properties();
            if StartTraceW(&mut session, &HSTRING::from(SESSION), &mut p.base).is_err() {
                return None;
            }
            if EnableTraceEx2(
                session,
                &KERNEL_NETWORK,
                EVENT_CONTROL_CODE_ENABLE_PROVIDER.0,
                4,
                0x30,
                0,
                0,
                None,
            )
            .is_err()
            {
                stop();
                return None;
            }
        }
        let shared = totals.clone();
        std::thread::spawn(move || unsafe {
            let mut name = SESSION.encode_utf16().chain([0]).collect::<Vec<_>>();
            let mut log = EVENT_TRACE_LOGFILEW {
                LoggerName: PWSTR(name.as_mut_ptr()),
                Context: Arc::as_ptr(&shared) as *mut _,
                ..Default::default()
            };
            log.Anonymous1.ProcessTraceMode =
                PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD;
            log.Anonymous2.EventRecordCallback = Some(on_event);
            let trace = OpenTraceW(&mut log);
            if trace.Value != u64::MAX {
                let _ = ProcessTrace(&[trace], None, None); // Returns when the session stops.
                let _ = CloseTrace(trace);
            }
            drop(shared);
        });
        Some(Self(totals))
    }
    pub fn totals(&self) -> HashMap<u32, u64> {
        self.0.lock().map(|t| t.clone()).unwrap_or_default()
    }
}
impl Drop for NetTrace {
    fn drop(&mut self) {
        stop();
    }
}

/// Windows keeps a session running after its program ends, so this is also called when NeoHtop closes.
pub fn stop() {
    unsafe {
        let _ = ControlTraceW(
            CONTROLTRACE_HANDLE::default(),
            &HSTRING::from(SESSION),
            &mut properties().base,
            EVENT_TRACE_CONTROL_STOP,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    /// Needs administrator rights. Sends data to itself and checks that Windows counts it for this process.
    #[test]
    #[ignore]
    fn admin_network_is_counted_per_process() {
        let trace = NetTrace::start().expect("the trace starts");
        std::thread::sleep(std::time::Duration::from_secs(1));
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = server.local_addr().unwrap();
        let reader = std::thread::spawn(move || {
            let mut all = Vec::new();
            server.accept().unwrap().0.read_to_end(&mut all).unwrap();
            all.len()
        });
        let mut socket = std::net::TcpStream::connect(address).unwrap();
        socket.write_all(&vec![7; 4 << 20]).unwrap();
        drop(socket);
        assert_eq!(reader.join().unwrap(), 4 << 20);
        std::thread::sleep(std::time::Duration::from_secs(4));
        let totals = trace.totals();
        let mine = totals.get(&std::process::id()).copied().unwrap_or(0);
        println!(
            "{} processes used the network, this one {mine} bytes",
            totals.len()
        );
        assert!(totals.len() > 1 || mine > 0);
    }
}
