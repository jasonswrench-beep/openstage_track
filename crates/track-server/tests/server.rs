//! Who may reach the server, and which files it gives out.

use std::fs;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::time::{Duration, Instant};

use tempfile::TempDir;
use track_server::{Sco, Settings, TrackServer};

const TIMEOUT: Duration = Duration::from_secs(2);

struct Fixture {
    server: TrackServer,
    /// Path of the player's folder, "/<token>/".
    base: String,
    _files: TempDir,
}

fn fixture() -> Fixture {
    let files = tempfile::tempdir().unwrap();
    let package = files.path().join("package");
    fs::create_dir_all(package.join("médiá files")).unwrap();
    fs::write(package.join("index.html"), "<p>course</p>").unwrap();
    fs::write(package.join("médiá files/clip.mp4"), "0123456789").unwrap();
    fs::write(files.path().join("secret.txt"), "secret").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(files.path().join("secret.txt"), package.join("link.txt")).unwrap();

    let server = TrackServer::start(&package, Settings::default()).unwrap();
    let url = server.launch(Sco::new("sco", "index.html")).unwrap();
    let path = url
        .strip_prefix(&format!("http://{}", server.address()))
        .unwrap();
    Fixture {
        base: path.strip_suffix("player").unwrap().to_string(),
        server,
        _files: files,
    }
}

/// Sends a request exactly as written, which HTTP clients would tidy up.
fn raw(address: SocketAddr, request_line: &str, headers: &str) -> String {
    let mut stream = TcpStream::connect_timeout(&address, TIMEOUT).unwrap();
    stream.set_read_timeout(Some(TIMEOUT)).unwrap();
    write!(
        stream,
        "{request_line} HTTP/1.1\r\n{headers}Connection: close\r\n\r\n"
    )
    .unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    response
}

fn get(fixture: &Fixture, path: &str, extra_headers: &str) -> String {
    let address = fixture.server.address();
    raw(
        address,
        &format!("GET {}{path}", fixture.base),
        &format!("Host: {address}\r\n{extra_headers}"),
    )
}

fn assert_status(response: &str, status: u16) {
    assert!(
        response.starts_with(&format!("HTTP/1.1 {status} ")),
        "expected {status}, got: {response}"
    );
}

/// This computer's address on its network, which other computers would use.
fn network_address() -> Option<IpAddr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    // Picks a route without sending anything.
    socket.connect(("192.0.2.1", 9)).ok()?;
    let ip = socket.local_addr().ok()?.ip();
    (!ip.is_loopback() && !ip.is_unspecified()).then_some(ip)
}

#[test]
fn refuses_connections_from_other_computers() {
    let fixture = fixture();
    let address = fixture.server.address();
    assert_eq!(address.ip(), Ipv4Addr::LOCALHOST);
    TcpStream::connect_timeout(&address, TIMEOUT).expect("this computer can connect");

    let Some(ip) = network_address() else {
        eprintln!("No network here, so only the bound address was checked.");
        return;
    };
    // An open server is reachable this way, so a refusal below means something.
    let open = TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0)).unwrap();
    let open_port = open.local_addr().unwrap().port();
    TcpStream::connect_timeout(&SocketAddr::new(ip, open_port), TIMEOUT).unwrap();

    let outside = SocketAddr::new(ip, address.port());
    assert!(TcpStream::connect_timeout(&outside, TIMEOUT).is_err());
}

#[test]
fn refuses_other_host_names_and_origins() {
    let fixture = fixture();
    let address = fixture.server.address();
    let player = format!("GET {}player", fixture.base);
    assert_status(&get(&fixture, "player", ""), 200);
    assert_status(&raw(address, &player, "Host: evil.example\r\n"), 403);
    assert_status(&raw(address, &player, "Host: localhost\r\n"), 403);
    assert_status(
        &get(&fixture, "player", "Origin: http://evil.example\r\n"),
        403,
    );
    let host = format!("Host: {address}\r\n");
    assert_status(&raw(address, "GET /player", &host), 404);
    assert_status(&raw(address, "GET /wrong-token/player", &host), 404);
}

#[test]
fn serves_package_files_only() {
    let fixture = fixture();
    let index = get(&fixture, "course/index.html?lesson=1", "");
    assert_status(&index, 200);
    assert!(index.contains("content-type: text/html"));
    assert!(index.contains("cache-control: no-store"));

    for path in [
        "course/../../secret.txt",
        "course/..%2f..%2fsecret.txt",
        "course/%2e%2e/secret.txt",
        "course/..%5csecret.txt",
        "course/C:/secret.txt",
        "course//index.html",
        "course/index.html%00",
        "course/link.txt",
        "course/missing.html",
        "course/m%C3%A9di%C3%A1%20files",
    ] {
        let response = get(&fixture, path, "");
        assert_status(&response, 404);
        assert!(!response.contains("secret"), "{path}");
    }
}

#[test]
fn serves_part_of_a_file_for_video() {
    let response = get(
        &fixture(),
        "course/m%C3%A9di%C3%A1%20files/clip.mp4",
        "Range: bytes=2-4\r\n",
    );
    assert_status(&response, 206);
    assert!(response.contains("content-type: video/mp4"));
    assert!(response.ends_with("\r\n\r\n234"));
}

/// Answering before the body arrives makes the server drop the connection, and
/// Windows then discards the answer too.
#[test]
fn waits_for_a_request_body_that_arrives_late() {
    let fixture = fixture();
    let address = fixture.server.address();
    let mut stream = TcpStream::connect_timeout(&address, TIMEOUT).unwrap();
    stream.set_read_timeout(Some(TIMEOUT)).unwrap();
    let headers = format!(
        "POST {}start HTTP/1.1\r\nHost: {address}\r\nContent-Length: 2\r\n",
        fixture.base
    );
    write!(stream, "{headers}\r\n").unwrap();
    std::thread::sleep(Duration::from_millis(200));
    write!(stream, "{{}}").unwrap();
    // The connection must still work for a second request.
    write!(stream, "{headers}Connection: close\r\n\r\n{{}}").unwrap();
    let mut responses = String::new();
    stream.read_to_string(&mut responses).unwrap();
    assert_eq!(responses.matches("HTTP/1.1 200 ").count(), 2, "{responses}");
}

#[test]
fn rejects_launch_files_outside_the_package() {
    let fixture = fixture();
    for launch in [
        "",
        "../secret.txt",
        "/index.html",
        "https://example.com/",
        "//example.com/a",
    ] {
        assert!(
            fixture.server.launch(Sco::new("sco", launch)).is_err(),
            "{launch}"
        );
    }
    assert!(fixture
        .server
        .launch(Sco::new("sco", "a b/c.html?x=../1#y"))
        .is_ok());
}

#[test]
fn stops_when_dropped() {
    let fixture = fixture();
    let address = fixture.server.address();
    drop(fixture);
    let start = Instant::now();
    while TcpStream::connect_timeout(&address, TIMEOUT).is_ok() {
        assert!(start.elapsed() < Duration::from_secs(5), "still listening");
        std::thread::sleep(Duration::from_millis(10));
    }
}
