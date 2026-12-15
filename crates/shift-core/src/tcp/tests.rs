use super::*;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, TcpListener, TcpStream};
use windows::Win32::NetworkManagement::IpHelper::{
    MIB_TCP_STATE_CLOSED, MIB_TCP_STATE_DELETE_TCB, MIB_TCP_STATE_TIME_WAIT,
};

fn row_v4(pid: u32, state: MIB_TCP_STATE, port: u16) -> [u32; 6] {
    [state.0 as u32, 0, u32::from(port.to_be()), 0, 0, pid]
}

#[test]
fn listeners_are_sorted_and_shared_ports_appear_once_per_owner() {
    let mut owners = Snapshot::new();
    let mut v4 = vec![3];
    v4.extend(row_v4(15, MIB_TCP_STATE_LISTEN, 5192));
    v4.extend(row_v4(15, MIB_TCP_STATE_LISTEN, 443));
    v4.extend(row_v4(16, MIB_TCP_STATE_LISTEN, 5192));
    let mut v6 = vec![1];
    v6.extend([0; 5]); // local address and scope
    v6.push(0xffff_0000 | u32::from(5192u16.to_be()));
    v6.extend([0; 6]); // remote address, scope and port
    v6.extend([MIB_TCP_STATE_LISTEN.0 as u32, 15]);
    parse(&IPV4, &v4, v4.len() * WORD, &mut owners).unwrap();
    parse(&IPV6, &v6, v6.len() * WORD, &mut owners).unwrap();
    normalize(&mut owners);
    assert_eq!(owners[&15].ports, [443, 5192]);
    assert_eq!(owners[&16].ports, [5192]);
    assert_eq!(owners[&15].connections, 0);
}

#[test]
fn counts_each_live_socket_and_skips_closed_or_retired_entries() {
    let states = [
        MIB_TCP_STATE_CLOSED,
        MIB_TCP_STATE_SYN_SENT,
        MIB_TCP_STATE_SYN_RCVD,
        MIB_TCP_STATE_ESTAB,
        MIB_TCP_STATE_ESTAB,
        MIB_TCP_STATE_FIN_WAIT1,
        MIB_TCP_STATE_FIN_WAIT2,
        MIB_TCP_STATE_CLOSE_WAIT,
        MIB_TCP_STATE_CLOSING,
        MIB_TCP_STATE_LAST_ACK,
        MIB_TCP_STATE_TIME_WAIT,
        MIB_TCP_STATE_DELETE_TCB,
    ];
    let mut words = vec![states.len() as u32];
    for state in states {
        words.extend(row_v4(20, state, 5192));
    }
    let mut owners = Snapshot::new();
    parse(&IPV4, &words, words.len() * WORD, &mut owners).unwrap();
    assert_eq!(owners[&20].connections, 9);
    assert!(owners[&20].ports.is_empty());
}

#[test]
fn rejects_truncated_tables_and_impossible_lengths() {
    for layout in [&IPV4, &IPV6] {
        let mut owners = Snapshot::new();
        parse(layout, &[0], WORD, &mut owners).unwrap();
        assert!(parse(layout, &[], 0, &mut owners).is_err());
        assert!(parse(layout, &[0], WORD + 1, &mut owners).is_err());
        assert!(parse(layout, &[u32::MAX], WORD, &mut owners).is_err());
        let mut words = vec![0; layout.start + layout.stride];
        words[0] = 1;
        assert!(parse(layout, &words, words.len() * WORD - 1, &mut owners).is_err());
        assert!(owners.is_empty());
    }
}

fn assert_loopback(ip: IpAddr) {
    let listener = match TcpListener::bind((ip, 0)) {
        Ok(listener) => listener,
        Err(err) if ip.is_ipv6() && matches!(err.raw_os_error(), Some(10047 | 10049)) => return,
        Err(err) => panic!("loopback bind failed: {err}"),
    };
    let address = listener.local_addr().unwrap();
    let client = TcpStream::connect(address).unwrap();
    let (server, _) = listener.accept().unwrap();
    let owners = snapshot().unwrap();
    let owner = &owners[&std::process::id()];
    assert!(owner.ports.contains(&address.port()));
    assert!(owner.ports.windows(2).all(|pair| pair[0] < pair[1]));
    // Both endpoints are owned by this same test process.
    assert!(owner.connections >= 2);
    drop((server, client, listener));
}

#[test]
fn reads_own_ipv4_listener_and_endpoints() {
    assert_loopback(Ipv4Addr::LOCALHOST.into());
}

#[test]
fn reads_own_ipv6_listener_and_endpoints_when_available() {
    assert_loopback(Ipv6Addr::LOCALHOST.into());
}
