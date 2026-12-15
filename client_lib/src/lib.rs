use socket2::{Domain, Protocol, SockAddr, Socket, Type};
use std::collections::BTreeMap;
use std::ffi::CStr;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::net::SocketAddr;
use std::os::raw::c_char;
use std::path::Path;
use tokio::net::UdpSocket;
use tokio::time::{timeout, Duration, Instant};

const MAX_RETRIES: usize = 30;
const INITIAL_ACK_TIMEOUT: Duration = Duration::from_millis(250);
const MAX_ACK_TIMEOUT: Duration = Duration::from_millis(1000);
const DEFAULT_WINDOW_SIZE: usize = 32;
const PROGRESS_INTERVAL: Duration = Duration::from_millis(250);
const MAX_UDP_BLOCK_SIZE: usize = 65_000;
const SAFE_WAN_BLOCK_SIZE: usize = 1200;
const PROBE_FALLBACK_RETRIES: usize = 2;
const SOCKET_BUFFER_SIZES: &[usize] = &[2 * 1024 * 1024, 1024 * 1024, 512 * 1024, 262_144, 65_536];

pub type RtkProgressCallback = Option<extern "C" fn(u64, u64, u64)>;

struct InFlightChunk {
    packet: Vec<u8>,
    expected_len: u64,
    last_sent: Instant,
    retries: usize,
}

fn is_msg_too_long(err: &std::io::Error) -> bool {
    matches!(err.raw_os_error(), Some(40 | 90 | 10040))
}

fn bind_configured_udp_socket(target_addr: SocketAddr) -> Result<UdpSocket, std::io::Error> {
    let domain = if target_addr.is_ipv6() {
        Domain::IPV6
    } else {
        Domain::IPV4
    };
    let socket = Socket::new(domain, Type::DGRAM, Some(Protocol::UDP))?;
    socket.set_nonblocking(true)?;

    for &size in SOCKET_BUFFER_SIZES {
        if socket.set_send_buffer_size(size).is_ok() {
            break;
        }
    }
    for &size in SOCKET_BUFFER_SIZES {
        if socket.set_recv_buffer_size(size).is_ok() {
            break;
        }
    }

    let bind_addr = if target_addr.is_ipv6() {
        SocketAddr::from(([0u16; 8], 0))
    } else {
        SocketAddr::from(([0, 0, 0, 0], 0))
    };
    socket.bind(&SockAddr::from(bind_addr))?;

    let std_socket: std::net::UdpSocket = socket.into();
    UdpSocket::from_std(std_socket)
}

fn clean_host_str(host: &str) -> &str {
    host.trim().trim_start_matches('[').trim_end_matches(']')
}

async fn resolve_server_addr(host: &str, port: u16) -> Result<SocketAddr, String> {
    let clean_host = clean_host_str(host);
    let addrs: Vec<SocketAddr> = tokio::net::lookup_host((clean_host, port))
        .await
        .map_err(|e| e.to_string())?
        .collect();
    addrs
        .iter()
        .copied()
        .find(|addr| addr.is_ipv4())
        .or_else(|| addrs.into_iter().next())
        .ok_or_else(|| "No address found for server".to_string())
}

fn format_http_register_url(host: &str, port: u16) -> String {
    let clean_host = clean_host_str(host);
    if clean_host.contains(':') {
        format!("http://[{}]:{}/api/register", clean_host, port)
    } else {
        format!("http://{}:{}/api/register", clean_host, port)
    }
}

fn build_http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
}

#[allow(clippy::too_many_arguments)]
fn handle_ack_packet(
    ack_bytes: &[u8],
    packet_code: &[u8],
    start_offset: u64,
    file_size: u64,
    transfer_started: Instant,
    in_flight: &mut BTreeMap<u64, InFlightChunk>,
    confirmed_bytes: &mut u64,
    last_progress_report: &mut Option<Instant>,
    rto: &mut Duration,
    any_ack_received: &mut bool,
    probing_mtu: &mut bool,
    progress_callback: RtkProgressCallback,
) {
    let Ok(ack) = common::AckPacket::parse(ack_bytes) else {
        return;
    };
    if ack.packet_code != packet_code {
        return;
    }
    let valid = in_flight
        .get(&ack.seek_begin)
        .map(|c| c.expected_len == ack.bytes_received)
        .unwrap_or(false);
    if !valid {
        return;
    }

    if let Some(chunk) = in_flight.remove(&ack.seek_begin) {
        let now = Instant::now();
        if chunk.retries == 0 {
            let sample_rtt = now.duration_since(chunk.last_sent);
            *rto = sample_rtt
                .saturating_mul(3)
                .clamp(INITIAL_ACK_TIMEOUT, MAX_ACK_TIMEOUT);
        }
        *any_ack_received = true;
        *probing_mtu = false;
        *confirmed_bytes = confirmed_bytes.saturating_add(chunk.expected_len);

        if let Some(callback) = progress_callback {
            let should_report = last_progress_report
                .map(|last| now.duration_since(last) >= PROGRESS_INTERVAL)
                .unwrap_or(true)
                || start_offset.saturating_add(*confirmed_bytes) >= file_size;

            if should_report {
                let elapsed = now.duration_since(transfer_started).as_secs_f64();
                let bytes_per_second = if elapsed > 0.0 {
                    (*confirmed_bytes as f64 / elapsed) as u64
                } else {
                    0
                };
                callback(
                    start_offset.saturating_add(*confirmed_bytes).min(file_size),
                    file_size,
                    bytes_per_second,
                );
                *last_progress_report = Some(now);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn send_windowed_file(
    socket: &UdpSocket,
    server_addr: SocketAddr,
    file: &mut File,
    packet_code: &[u8],
    start_offset: u64,
    file_size: u64,
    block_size: usize,
    window_size: usize,
    progress_callback: RtkProgressCallback,
) -> Result<(), String> {
    let mut next_offset = start_offset;
    let mut confirmed_bytes = 0u64;
    let transfer_started = Instant::now();
    let mut last_progress_report: Option<Instant> = None;
    let mut effective_block_size = block_size;
    let mut probing_mtu = effective_block_size > SAFE_WAN_BLOCK_SIZE
        && file_size.saturating_sub(start_offset) > SAFE_WAN_BLOCK_SIZE as u64;
    let mut any_ack_received = false;
    let mut rto = INITIAL_ACK_TIMEOUT;

    if let Some(callback) = progress_callback {
        callback(start_offset.min(file_size), file_size, 0);
    }
    let mut in_flight: BTreeMap<u64, InFlightChunk> = BTreeMap::new();
    let mut read_buf = vec![0u8; block_size];
    let mut ack_buf = [0u8; 1024];
    file.seek(SeekFrom::Start(start_offset))
        .map_err(|e| e.to_string())?;

    while next_offset < file_size || !in_flight.is_empty() {
        let active_window = if probing_mtu { 1 } else { window_size };
        while next_offset < file_size && in_flight.len() < active_window {
            let to_read = ((file_size - next_offset) as usize).min(effective_block_size);
            let n = file
                .read(&mut read_buf[..to_read])
                .map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            let packet = common::UdpPacket::serialize(1, packet_code, next_offset, &read_buf[..n]);
            match socket.send_to(&packet, server_addr).await {
                Ok(_) => {
                    in_flight.insert(
                        next_offset,
                        InFlightChunk {
                            packet,
                            expected_len: n as u64,
                            last_sent: Instant::now(),
                            retries: 0,
                        },
                    );
                    next_offset += n as u64;
                }
                Err(e) if is_msg_too_long(&e) && effective_block_size > SAFE_WAN_BLOCK_SIZE => {
                    eprintln!(
                        "[rtk_upload] UDP send EMSGSIZE with block_size={}, falling back to {} bytes",
                        effective_block_size, SAFE_WAN_BLOCK_SIZE
                    );
                    effective_block_size = SAFE_WAN_BLOCK_SIZE;
                    probing_mtu = false;
                    file.seek(SeekFrom::Start(next_offset))
                        .map_err(|err| err.to_string())?;
                    continue;
                }
                Err(e) => return Err(e.to_string()),
            }
        }

        match timeout(Duration::from_millis(10), socket.recv_from(&mut ack_buf)).await {
            Ok(Ok((len, src))) => {
                if src == server_addr {
                    handle_ack_packet(
                        &ack_buf[..len],
                        packet_code,
                        start_offset,
                        file_size,
                        transfer_started,
                        &mut in_flight,
                        &mut confirmed_bytes,
                        &mut last_progress_report,
                        &mut rto,
                        &mut any_ack_received,
                        &mut probing_mtu,
                        progress_callback,
                    );
                }
                loop {
                    match socket.try_recv_from(&mut ack_buf) {
                        Ok((len, src)) => {
                            if src == server_addr {
                                handle_ack_packet(
                                    &ack_buf[..len],
                                    packet_code,
                                    start_offset,
                                    file_size,
                                    transfer_started,
                                    &mut in_flight,
                                    &mut confirmed_bytes,
                                    &mut last_progress_report,
                                    &mut rto,
                                    &mut any_ack_received,
                                    &mut probing_mtu,
                                    progress_callback,
                                );
                            }
                        }
                        Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                        Err(e) => return Err(e.to_string()),
                    }
                }
            }
            Ok(Err(e)) => return Err(e.to_string()),
            _ => {}
        }

        let now = Instant::now();
        if probing_mtu && !any_ack_received {
            if let Some(chunk) = in_flight.get(&start_offset) {
                if now.duration_since(chunk.last_sent) >= rto
                    && chunk.retries >= PROBE_FALLBACK_RETRIES
                {
                    eprintln!(
                        "[rtk_upload] No ACK for {} byte probe after {} retries, falling back to {} byte MTU-safe blocks",
                        effective_block_size, PROBE_FALLBACK_RETRIES, SAFE_WAN_BLOCK_SIZE
                    );
                    effective_block_size = SAFE_WAN_BLOCK_SIZE;
                    probing_mtu = false;
                    in_flight.clear();
                    next_offset = start_offset;
                    file.seek(SeekFrom::Start(start_offset))
                        .map_err(|e| e.to_string())?;
                    continue;
                }
            }
        }

        let mut split_offsets = Vec::new();
        for (&offset, chunk) in in_flight.iter_mut() {
            let chunk_timeout = if !any_ack_received {
                INITIAL_ACK_TIMEOUT
            } else {
                rto.saturating_mul(1 + chunk.retries.min(3) as u32)
                    .min(MAX_ACK_TIMEOUT)
            };
            if now.duration_since(chunk.last_sent) >= chunk_timeout {
                if chunk.retries >= MAX_RETRIES {
                    return Err(format!(
                        "Timeout at offset {} after {} retries",
                        offset, MAX_RETRIES
                    ));
                }
                match socket.send_to(&chunk.packet, server_addr).await {
                    Ok(_) => {
                        chunk.retries += 1;
                        chunk.last_sent = Instant::now();
                    }
                    Err(e)
                        if is_msg_too_long(&e)
                            && chunk.expected_len > SAFE_WAN_BLOCK_SIZE as u64 =>
                    {
                        split_offsets.push(offset);
                    }
                    Err(e) => return Err(e.to_string()),
                }
            }
        }

        if !split_offsets.is_empty() {
            effective_block_size = SAFE_WAN_BLOCK_SIZE;
            probing_mtu = false;
            for offset in split_offsets {
                if let Some(chunk) = in_flight.remove(&offset) {
                    let parsed = common::UdpPacket::parse(&chunk.packet)?;
                    let payload = parsed.data.to_vec();
                    for (idx, sub_data) in payload.chunks(SAFE_WAN_BLOCK_SIZE).enumerate() {
                        let sub_offset = offset + (idx * SAFE_WAN_BLOCK_SIZE) as u64;
                        let sub_packet =
                            common::UdpPacket::serialize(1, packet_code, sub_offset, sub_data);
                        socket
                            .send_to(&sub_packet, server_addr)
                            .await
                            .map_err(|e| e.to_string())?;
                        in_flight.insert(
                            sub_offset,
                            InFlightChunk {
                                packet: sub_packet,
                                expected_len: sub_data.len() as u64,
                                last_sent: Instant::now(),
                                retries: 0,
                            },
                        );
                    }
                }
            }
        }
    }
    Ok(())
}

async fn send_end_with_retry(
    socket: &UdpSocket,
    server_addr: SocketAddr,
    packet_code: &[u8],
    file_size: u64,
) -> Result<(), String> {
    let packet = common::UdpPacket::serialize(0, packet_code, file_size, &[]);
    let mut ack_buf = [0u8; 1024];
    for _ in 0..=MAX_RETRIES {
        socket
            .send_to(&packet, server_addr)
            .await
            .map_err(|e| e.to_string())?;
        let deadline = Instant::now() + INITIAL_ACK_TIMEOUT;
        while let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
            if remaining.is_zero() {
                break;
            }
            match timeout(remaining, socket.recv_from(&mut ack_buf)).await {
                Ok(Ok((len, src))) => {
                    if src == server_addr {
                        if let Ok(ack) = common::AckPacket::parse(&ack_buf[..len]) {
                            if ack.packet_code == packet_code
                                && ack.seek_begin == file_size
                                && ack.bytes_received == 0
                            {
                                return Ok(());
                            }
                        }
                    }
                }
                Ok(Err(e)) => return Err(e.to_string()),
                Err(_) => break,
            }
        }
    }
    Err("End packet ACK timeout".to_string())
}

/// Exposes the upload logic to C-compatible programs.
///
/// # Arguments
/// - `c_file_path`: Path to the file to upload (null-terminated UTF-8 string).
/// - `c_server_ip`: Server IP address (null-terminated UTF-8 string).
/// - `udp_port`: Server UDP port.
/// - `http_port`: Server HTTP port.
/// - `block_size`: Size of each chunk in bytes (e.g. 16384).
///
/// # Returns
/// - `0` for success
/// - `-1` for invalid C string parameters
/// - `-2` if the file doesn't exist or can't be read
/// - `-3` if the hash computation fails
/// - `-4` if the HTTP registration fails
/// - `-5` if the Server IP or UDP address is invalid
/// - `-6` if the local UDP socket fails to bind
/// - `-7` if the UDP transmission fails
#[no_mangle]
pub extern "C" fn rtk_upload_file(
    c_file_path: *const c_char,
    c_server_ip: *const c_char,
    udp_port: u16,
    http_port: u16,
    block_size: usize,
) -> i32 {
    upload_file_impl(
        c_file_path,
        c_server_ip,
        udp_port,
        http_port,
        block_size,
        std::ptr::null(),
        None,
    )
}

#[no_mangle]
pub extern "C" fn rtk_upload_file_with_password(
    c_file_path: *const c_char,
    c_server_ip: *const c_char,
    udp_port: u16,
    http_port: u16,
    block_size: usize,
    c_password: *const c_char,
) -> i32 {
    upload_file_impl(
        c_file_path,
        c_server_ip,
        udp_port,
        http_port,
        block_size,
        c_password,
        None,
    )
}

/// Uploads a file and reports confirmed transfer progress through a C callback.
///
/// The callback arguments are:
/// - confirmed bytes (ACKed by the server, including resume offset)
/// - total file bytes
/// - effective confirmed bytes per second for this upload session
#[no_mangle]
pub extern "C" fn rtk_upload_file_with_password_and_progress(
    c_file_path: *const c_char,
    c_server_ip: *const c_char,
    udp_port: u16,
    http_port: u16,
    block_size: usize,
    c_password: *const c_char,
    progress_callback: RtkProgressCallback,
) -> i32 {
    upload_file_impl(
        c_file_path,
        c_server_ip,
        udp_port,
        http_port,
        block_size,
        c_password,
        progress_callback,
    )
}

fn upload_file_impl(
    c_file_path: *const c_char,
    c_server_ip: *const c_char,
    udp_port: u16,
    http_port: u16,
    block_size: usize,
    c_password: *const c_char,
    progress_callback: RtkProgressCallback,
) -> i32 {
    if c_file_path.is_null() || c_server_ip.is_null() {
        return -1;
    }

    let password_str = if c_password.is_null() {
        None
    } else {
        unsafe {
            match CStr::from_ptr(c_password).to_str() {
                Ok(s) => {
                    if s.is_empty() {
                        None
                    } else {
                        Some(s.to_string())
                    }
                }
                Err(_) => return -1,
            }
        }
    };

    let file_path_str = unsafe {
        match CStr::from_ptr(c_file_path).to_str() {
            Ok(s) => s,
            Err(_) => return -1,
        }
    };

    let server_ip_str = unsafe {
        match CStr::from_ptr(c_server_ip).to_str() {
            Ok(s) => s,
            Err(_) => return -1,
        }
    };

    let path = Path::new(file_path_str);
    if !path.exists() {
        return -2;
    }

    if block_size == 0 || block_size > MAX_UDP_BLOCK_SIZE {
        eprintln!(
            "[rtk_upload] Invalid block_size {}: must be in 1..={}",
            block_size, MAX_UDP_BLOCK_SIZE
        );
        return -7;
    }

    // Initialize tokio runtime for execution
    let rt = match tokio::runtime::Runtime::new() {
        Ok(r) => r,
        Err(_) => return -6,
    };

    rt.block_on(async {
        // Calculate hash
        let mut file = match File::open(path) {
            Ok(f) => f,
            Err(_) => return -2,
        };

        let mut hasher = xxhash_rust::xxh3::Xxh3::new();
        let mut hash_buf = vec![0u8; 65536];
        loop {
            let n = match file.read(&mut hash_buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(_) => return -3,
            };
            hasher.update(&hash_buf[..n]);
        }
        let hash_result = hasher.digest();
        let hash_bytes = hash_result.to_be_bytes();

        let packet_code_bytes = common::generate_packet_code_from_hash(&hash_bytes);
        let packet_code_str = common::bytes_to_unique_id(&packet_code_bytes);

        let file_size = match file.metadata() {
            Ok(m) => m.len(),
            Err(_) => return -2,
        };
        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("unknown")
            .to_string();

        let mut seek_begin = 0u64;

        // HTTP Registration
        let client = build_http_client();
        let register_url = format_http_register_url(server_ip_str, http_port);
        let reg_res = client
            .post(&register_url)
            .json(&serde_json::json!({
                "packet_code": packet_code_str,
                "file_name": file_name,
                "file_size": file_size,
                "password": password_str,
            }))
            .send()
            .await;

        // Note: we warn but do not strictly abort if registration fails, to support direct UDP transmission fallback.
        if let Ok(resp) = reg_res {
            if resp.status().is_success() {
                if let Ok(json) = resp.json::<serde_json::Value>().await {
                    if let Some(offset) = json.get("bytes_received").and_then(|v| v.as_u64()) {
                        let b_size = block_size as u64;
                        seek_begin = (offset / b_size) * b_size;
                        // Rewind one window because the server high-water mark may include out-of-order chunks.
                        seek_begin = seek_begin
                            .saturating_sub(DEFAULT_WINDOW_SIZE as u64 * b_size)
                            .min(file_size);
                    }
                }
            }
        }

        // UDP Address DNS Resolution
        let server_udp_addr: SocketAddr = match resolve_server_addr(server_ip_str, udp_port).await {
            Ok(addr) => addr,
            Err(e) => {
                eprintln!("[rtk_upload] DNS/address resolution failed: {}", e);
                return -5;
            }
        };

        // Bind UDP socket configured with large OS socket buffers and matching address family
        let udp_socket = match bind_configured_udp_socket(server_udp_addr) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("[rtk_upload] Failed to bind UDP socket: {}", e);
                return -6;
            }
        };

        // Windowed transmission: keep multiple chunks in flight to hide network RTT.
        if let Err(e) = send_windowed_file(
            &udp_socket,
            server_udp_addr,
            &mut file,
            &packet_code_bytes,
            seek_begin,
            file_size,
            block_size,
            DEFAULT_WINDOW_SIZE,
            progress_callback,
        )
        .await
        {
            eprintln!("[rtk_upload] UDP data transfer failed: {}", e);
            return -7;
        }

        if let Err(e) =
            send_end_with_retry(&udp_socket, server_udp_addr, &packet_code_bytes, file_size).await
        {
            eprintln!("[rtk_upload] UDP end packet failed: {}", e);
            return -7;
        }

        0 // Success
    })
}

#[no_mangle]
pub extern "C" fn rtk_calculate_hash_id(
    c_file_path: *const c_char,
    out_buf: *mut c_char,
    max_len: usize,
) -> i32 {
    calculate_hash_id_impl(c_file_path, out_buf, max_len)
}

fn calculate_hash_id_impl(c_file_path: *const c_char, out_buf: *mut c_char, max_len: usize) -> i32 {
    if c_file_path.is_null() || out_buf.is_null() || max_len == 0 {
        return -1;
    }

    let file_path_str = unsafe {
        match CStr::from_ptr(c_file_path).to_str() {
            Ok(s) => s,
            Err(_) => return -1,
        }
    };

    let path = Path::new(file_path_str);
    let mut file = match File::open(path) {
        Ok(f) => f,
        Err(_) => return -2,
    };

    let mut hasher = xxhash_rust::xxh3::Xxh3::new();
    let mut hash_buf = vec![0u8; 65536];
    loop {
        let n = match file.read(&mut hash_buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(_) => return -3,
        };
        hasher.update(&hash_buf[..n]);
    }
    let hash_result = hasher.digest();
    let hash_bytes = hash_result.to_be_bytes();

    let packet_code_bytes = common::generate_packet_code_from_hash(&hash_bytes);
    let packet_code_str = common::bytes_to_unique_id(&packet_code_bytes);

    let bytes = packet_code_str.as_bytes();
    if bytes.len() >= max_len {
        return -8; // Buffer too small
    }

    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), out_buf as *mut u8, bytes.len());
        // Null-terminate the string
        std::ptr::write(out_buf.add(bytes.len()), 0);
    }

    0 // Success
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CString;
    use std::io::Write;
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::thread;

    fn unused_local_port() -> u16 {
        TcpListener::bind("127.0.0.1:0")
            .expect("bind ephemeral TCP port")
            .local_addr()
            .expect("local addr")
            .port()
    }

    type MockUdpServer = (
        u16,
        Arc<AtomicBool>,
        Arc<Mutex<Vec<u8>>>,
        thread::JoinHandle<()>,
    );

    fn run_mock_udp_server(max_accepted_datagram: Option<usize>) -> MockUdpServer {
        let sock = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP)).unwrap();
        let _ = sock.set_recv_buffer_size(1024 * 1024);
        let _ = sock.set_send_buffer_size(1024 * 1024);
        sock.bind(&SockAddr::from(SocketAddr::from(([127, 0, 0, 1], 0))))
            .unwrap();
        let std_sock: std::net::UdpSocket = sock.into();
        std_sock
            .set_read_timeout(Some(std::time::Duration::from_millis(50)))
            .unwrap();
        let port = std_sock.local_addr().unwrap().port();

        let stop = Arc::new(AtomicBool::new(false));
        let stop_clone = stop.clone();
        let received_chunks = Arc::new(Mutex::new(BTreeMap::<u64, Vec<u8>>::new()));
        let chunks_clone = received_chunks.clone();
        let assembled = Arc::new(Mutex::new(Vec::new()));
        let assembled_clone = assembled.clone();

        let handle = thread::spawn(move || {
            let mut buf = vec![0u8; 65535];
            while !stop_clone.load(Ordering::Relaxed) {
                match std_sock.recv_from(&mut buf) {
                    Ok((len, src)) => {
                        if let Some(limit) = max_accepted_datagram {
                            if len > limit {
                                continue;
                            }
                        }
                        if let Ok(pkt) = common::UdpPacket::parse(&buf[..len]) {
                            if pkt.status == 0 {
                                let ack = common::AckPacket::serialize(
                                    pkt.packet_code,
                                    pkt.seek_begin,
                                    0,
                                );
                                let _ = std_sock.send_to(&ack, src);

                                let chunks = chunks_clone.lock().unwrap();
                                let mut out = vec![0u8; pkt.seek_begin as usize];
                                for (&offset, data) in chunks.iter() {
                                    let start = offset as usize;
                                    let end = (start + data.len()).min(out.len());
                                    if start < end {
                                        out[start..end].copy_from_slice(&data[..(end - start)]);
                                    }
                                }
                                *assembled_clone.lock().unwrap() = out;
                            } else {
                                chunks_clone
                                    .lock()
                                    .unwrap()
                                    .insert(pkt.seek_begin, pkt.data.to_vec());
                                let ack = common::AckPacket::serialize(
                                    pkt.packet_code,
                                    pkt.seek_begin,
                                    pkt.data.len() as u64,
                                );
                                let _ = std_sock.send_to(&ack, src);
                            }
                        }
                    }
                    Err(ref e)
                        if matches!(
                            e.kind(),
                            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                        ) => {}
                    Err(_) => break,
                }
            }
        });

        (port, stop, assembled, handle)
    }

    fn create_temp_test_file(name: &str, size: usize) -> (std::path::PathBuf, Vec<u8>) {
        let mut path = std::env::temp_dir();
        let unique = format!(
            "rtk_test_{}_{}_{}.bin",
            name,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        path.push(unique);
        let data: Vec<u8> = (0..size).map(|i| ((i * 31 + 7) % 251) as u8).collect();
        let mut f = File::create(&path).unwrap();
        f.write_all(&data).unwrap();
        (path, data)
    }

    #[test]
    fn test_upload_16k_blocks_loopback() {
        let (udp_port, stop, assembled, handle) = run_mock_udp_server(None);
        let http_port = unused_local_port();
        let (file_path, expected) = create_temp_test_file("16k_loopback", 64 * 1024);

        let c_path = CString::new(file_path.to_str().unwrap()).unwrap();
        let c_host = CString::new("127.0.0.1").unwrap();
        let rc = rtk_upload_file(c_path.as_ptr(), c_host.as_ptr(), udp_port, http_port, 16384);

        stop.store(true, Ordering::Relaxed);
        let _ = handle.join();
        let _ = std::fs::remove_file(&file_path);

        assert_eq!(rc, 0);
        assert_eq!(*assembled.lock().unwrap(), expected);
    }

    #[test]
    fn test_upload_mtu_fallback_when_large_packets_dropped() {
        let (udp_port, stop, assembled, handle) = run_mock_udp_server(Some(1400));
        let http_port = unused_local_port();
        let (file_path, expected) = create_temp_test_file("mtu_fallback", 40 * 1024);

        let c_path = CString::new(file_path.to_str().unwrap()).unwrap();
        let c_host = CString::new("127.0.0.1").unwrap();
        let rc = rtk_upload_file(c_path.as_ptr(), c_host.as_ptr(), udp_port, http_port, 16384);

        stop.store(true, Ordering::Relaxed);
        let _ = handle.join();
        let _ = std::fs::remove_file(&file_path);

        assert_eq!(rc, 0);
        assert_eq!(*assembled.lock().unwrap(), expected);
    }

    #[test]
    fn test_end_ack_ignores_stale_data_acks() {
        let server_sock = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let server_addr = server_sock.local_addr().unwrap();
        let packet_code = vec![10u8, 20, 30, 40];
        let file_size = 4096u64;
        let code_clone = packet_code.clone();

        let server_thread = thread::spawn(move || {
            let mut buf = [0u8; 1024];
            let (_len, src) = server_sock.recv_from(&mut buf).unwrap();
            for i in 0..35u64 {
                let stale = common::AckPacket::serialize(&code_clone, i * 1024, 1024);
                let _ = server_sock.send_to(&stale, src);
            }
            let end_ack = common::AckPacket::serialize(&code_clone, file_size, 0);
            let _ = server_sock.send_to(&end_ack, src);
        });

        let rt = tokio::runtime::Runtime::new().unwrap();
        let res = rt.block_on(async {
            let client_sock = bind_configured_udp_socket(server_addr).unwrap();
            send_end_with_retry(&client_sock, server_addr, &packet_code, file_size).await
        });

        let _ = server_thread.join();
        assert!(res.is_ok(), "Expected END ACK to succeed: {:?}", res);
    }

    #[test]
    fn test_rejects_invalid_block_sizes() {
        let (file_path, _) = create_temp_test_file("invalid_bs", 1024);
        let c_path = CString::new(file_path.to_str().unwrap()).unwrap();
        let c_host = CString::new("127.0.0.1").unwrap();

        assert_eq!(
            rtk_upload_file(c_path.as_ptr(), c_host.as_ptr(), 5000, 8080, 0),
            -7
        );
        assert_eq!(
            rtk_upload_file(c_path.as_ptr(), c_host.as_ptr(), 5000, 8080, 90000),
            -7
        );

        let _ = std::fs::remove_file(&file_path);
    }

    #[test]
    #[ignore = "Requires live network access to sv2.piip.top:5000"]
    fn test_live_upload_sv2_piip_top() {
        let (file_path, _) = create_temp_test_file("live_sv2", 40 * 1024);
        let c_path = CString::new(file_path.to_str().unwrap()).unwrap();
        let c_host = CString::new("sv2.piip.top").unwrap();

        let rc = rtk_upload_file(c_path.as_ptr(), c_host.as_ptr(), 5000, 8080, 16384);
        let _ = std::fs::remove_file(&file_path);

        assert_eq!(rc, 0);
    }
}
