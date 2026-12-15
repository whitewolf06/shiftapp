//! Read both local TCP owner tables once. Keep no addresses or socket handles.
#[cfg(test)]
mod tests;

use std::{
    collections::HashMap,
    io,
    mem::{align_of, offset_of, size_of, size_of_val},
};
use windows::Win32::{
    Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_INVALID_DATA, ERROR_SUCCESS},
    NetworkManagement::IpHelper::{
        GetExtendedTcpTable, MIB_TCP_STATE, MIB_TCP_STATE_CLOSE_WAIT, MIB_TCP_STATE_CLOSING,
        MIB_TCP_STATE_ESTAB, MIB_TCP_STATE_FIN_WAIT1, MIB_TCP_STATE_FIN_WAIT2,
        MIB_TCP_STATE_LAST_ACK, MIB_TCP_STATE_LISTEN, MIB_TCP_STATE_SYN_RCVD,
        MIB_TCP_STATE_SYN_SENT, MIB_TCP6ROW_OWNER_PID, MIB_TCP6TABLE_OWNER_PID,
        MIB_TCPROW_OWNER_PID, MIB_TCPTABLE_OWNER_PID, TCP_TABLE_OWNER_PID_ALL,
    },
    Networking::WinSock::{ADDRESS_FAMILY, AF_INET, AF_INET6},
};

#[derive(Default, Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Network {
    pub ports: Vec<u16>,
    pub connections: usize,
}

type Snapshot = HashMap<u32, Network>;

// All offsets are in DWORDs. The IPv6 state field comes after the addresses and
// ports, whereas IPv4 puts it first. Use the SDK layout, including any padding.
const WORD: usize = size_of::<u32>();
struct Layout {
    family: ADDRESS_FAMILY,
    start: usize,
    stride: usize,
    state: usize,
    pid: usize,
    port: usize,
}

const IPV4: Layout = Layout {
    family: AF_INET,
    start: offset_of!(MIB_TCPTABLE_OWNER_PID, table) / WORD,
    stride: size_of::<MIB_TCPROW_OWNER_PID>() / WORD,
    state: offset_of!(MIB_TCPROW_OWNER_PID, dwState) / WORD,
    pid: offset_of!(MIB_TCPROW_OWNER_PID, dwOwningPid) / WORD,
    port: offset_of!(MIB_TCPROW_OWNER_PID, dwLocalPort) / WORD,
};
const IPV6: Layout = Layout {
    family: AF_INET6,
    start: offset_of!(MIB_TCP6TABLE_OWNER_PID, table) / WORD,
    stride: size_of::<MIB_TCP6ROW_OWNER_PID>() / WORD,
    state: offset_of!(MIB_TCP6ROW_OWNER_PID, dwState) / WORD,
    pid: offset_of!(MIB_TCP6ROW_OWNER_PID, dwOwningPid) / WORD,
    port: offset_of!(MIB_TCP6ROW_OWNER_PID, dwLocalPort) / WORD,
};
const _: () = {
    assert!(align_of::<MIB_TCPTABLE_OWNER_PID>() == align_of::<u32>());
    assert!(align_of::<MIB_TCP6TABLE_OWNER_PID>() == align_of::<u32>());
    assert!(offset_of!(MIB_TCPTABLE_OWNER_PID, dwNumEntries) == 0);
    assert!(offset_of!(MIB_TCP6TABLE_OWNER_PID, dwNumEntries) == 0);
};

fn failure(layout: &Layout, code: u32) -> String {
    let family = if layout.family == AF_INET {
        "IPv4"
    } else {
        "IPv6"
    };
    let message = io::Error::from_raw_os_error(code as i32);
    format!("GetExtendedTcpTable ({family}) — {message}")
}

fn parse(
    layout: &Layout,
    words: &[u32],
    bytes: usize,
    output: &mut Snapshot,
) -> Result<(), String> {
    let invalid = || failure(layout, ERROR_INVALID_DATA.0);
    if bytes > size_of_val(words) || bytes < layout.start * WORD {
        return Err(invalid());
    }
    let count = words[0] as usize;
    let body = &words[layout.start..bytes / WORD];
    // Divide the available length first so an excessive row count cannot overflow.
    if count > body.len() / layout.stride {
        return Err(invalid());
    }
    for row in body.chunks_exact(layout.stride).take(count) {
        let pid = row[layout.pid];
        match MIB_TCP_STATE(row[layout.state] as i32) {
            MIB_TCP_STATE_LISTEN => {
                // IP Helper stores a network-byte-order port in the low 16 bits.
                let port = u16::from_be(row[layout.port] as u16);
                output.entry(pid).or_default().ports.push(port);
            }
            MIB_TCP_STATE_SYN_SENT
            | MIB_TCP_STATE_SYN_RCVD
            | MIB_TCP_STATE_ESTAB
            | MIB_TCP_STATE_FIN_WAIT1
            | MIB_TCP_STATE_FIN_WAIT2
            | MIB_TCP_STATE_CLOSE_WAIT
            | MIB_TCP_STATE_CLOSING
            | MIB_TCP_STATE_LAST_ACK => {
                output.entry(pid).or_default().connections += 1;
            }
            _ => {}
        }
    }
    Ok(())
}

fn collect(layout: &Layout, output: &mut Snapshot) -> Result<(), String> {
    let mut words = Vec::<u32>::new();
    // A listener can appear between the size query and the read. Bound retries
    // and reserve some spare rows so routine socket churn needs only one read.
    for _ in 0..6 {
        let mut size = u32::try_from(size_of_val(words.as_slice()))
            .map_err(|_| failure(layout, ERROR_INVALID_DATA.0))?;
        let data = (!words.is_empty()).then(|| words.as_mut_ptr().cast());
        // SAFETY: the initial null pointer requests the length. Otherwise size is
        // exactly the writable length of the aligned, initialized DWORD vector.
        // The synchronous call neither takes ownership nor retains the buffer.
        let status = unsafe {
            GetExtendedTcpTable(
                data,
                &mut size,
                false,
                u32::from(layout.family.0),
                TCP_TABLE_OWNER_PID_ALL,
                0,
            )
        };
        if status == ERROR_SUCCESS.0 {
            return parse(layout, &words, size as usize, output);
        }
        if status != ERROR_INSUFFICIENT_BUFFER.0 {
            return Err(failure(layout, status));
        }
        let requested = (size as usize).div_ceil(WORD) + 32 * layout.stride;
        words
            .try_reserve_exact(requested.saturating_sub(words.len()))
            .map_err(|error| error.to_string())?;
        words.resize(requested, 0);
    }
    Err(failure(layout, ERROR_INSUFFICIENT_BUFFER.0))
}

fn normalize(owners: &mut Snapshot) {
    for owner in owners.values_mut() {
        owner.ports.sort_unstable();
        owner.ports.dedup();
    }
}

pub fn snapshot() -> Result<HashMap<u32, Network>, String> {
    let mut owners = HashMap::new();
    collect(&IPV4, &mut owners)?;
    collect(&IPV6, &mut owners)?;
    normalize(&mut owners);
    Ok(owners)
}
