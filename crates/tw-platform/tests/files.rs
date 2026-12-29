#![cfg(target_os = "macos")]

use std::fs::{File, OpenOptions};
use std::io::Read;
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::MetadataExt;

use tw_core::{OpenFiles, ProcDetails};

fn own_open_files() -> OpenFiles {
    tw_platform::open_files(std::process::id() as i32).expect("own open files")
}

fn own_details() -> ProcDetails {
    tw_platform::details(std::process::id() as i32).expect("own details")
}

#[test]
fn memory_threads_and_files_being_written_are_reported() {
    let path = std::env::temp_dir().join(format!("tw-written-{}", std::process::id()));
    let file = File::create(&path).expect("create");
    // The kernel reports the real path, with links such as `/var` followed.
    let real = std::fs::canonicalize(&path).expect("real path");
    let seen = own_details();
    assert!(seen.writing.contains(&real), "{:?}", seen.writing);
    assert!(seen.memory > 0 && seen.threads > 0, "{seen:?}");
    drop(file);
    let _read = File::open(&path).expect("open");
    assert!(!own_details().writing.contains(&real));
    std::fs::remove_file(&path).expect("remove");
}

#[test]
fn a_file_being_read_reports_its_position_and_size() {
    let path = std::env::temp_dir().join(format!("tw-files-{}", std::process::id()));
    std::fs::write(&path, vec![7u8; 100_000]).expect("write");
    let inode = std::fs::metadata(&path).expect("metadata").ino();
    let found = || {
        let mut reading = own_open_files().reading;
        reading.retain(|f| f.inode == inode);
        reading
    };

    let mut file = File::open(&path).expect("open");
    file.read_exact(&mut [0u8; 30_000]).expect("read");
    let seen = found();
    assert_eq!(seen.len(), 1, "{seen:?}");
    assert_eq!((seen[0].position, seen[0].size), (30_000, 100_000));
    drop(file);

    // Files open for writing are left out, with or without reading too.
    let _written = OpenOptions::new().append(true).open(&path).expect("open");
    let _both = OpenOptions::new()
        .read(true)
        .write(true)
        .open(&path)
        .expect("open");
    assert_eq!(found(), []);
    std::fs::remove_file(&path).expect("remove");
}

// The only test here that opens sockets, so the count moves only because of it.
#[test]
fn established_tcp_connections_are_counted() {
    let before = own_open_files().tcp_connections;
    let listener = TcpListener::bind("127.0.0.1:0").expect("listen");
    assert_eq!(own_open_files().tcp_connections, before);
    let _client = TcpStream::connect(listener.local_addr().expect("address")).expect("connect");
    let _server = listener.accept().expect("accept");
    // Both ends belong to this process.
    assert_eq!(own_open_files().tcp_connections, before + 2);
    assert_remote_end(listener.local_addr().expect("address"));

    let listener = TcpListener::bind("[::1]:0").expect("listen on IPv6");
    let address = listener.local_addr().expect("address");
    let _client = TcpStream::connect(address).expect("connect");
    let _server = listener.accept().expect("accept");
    assert_remote_end(address);
}

/// Checks that the client's connection to `address` is listed as established.
fn assert_remote_end(address: std::net::SocketAddr) {
    let peers = own_details().peers;
    assert!(
        peers
            .iter()
            .any(|p| p.address == address && p.state == "established"),
        "{address} not in {peers:?}"
    );
}
