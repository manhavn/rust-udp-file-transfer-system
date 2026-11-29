use clap::Parser;
use socket2::{Domain, Protocol, SockAddr, Socket, Type};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::net::SocketAddr;
use std::path::Path;
use tokio::net::UdpSocket;
use tokio::time::{timeout, Duration, Instant};

#[derive(Parser, Debug)]
#[command(name = "rtk-client")]
#[command(about = "Client truyền tải file qua UDP đáng tin cậy", long_about = None)]
struct Args {
    /// Đường dẫn tới file cần upload
    #[arg(env = "FILE_PATH")]
    file: String,

    /// Địa chỉ IP của Server
    #[arg(short, long, env = "SERVER_IP", default_value = "127.0.0.1")]
    server_ip: String,

    /// Cổng UDP của Server
    #[arg(short, long, env = "UDP_PORT", default_value_t = 5000)]
    udp_port: u16,

    /// Cổng HTTP của Server
    #[arg(short = 't', long, env = "HTTP_PORT", default_value_t = 8080)]
    http_port: u16,

    /// Kích thước mỗi khối dữ liệu UDP gửi đi (bytes)
    #[arg(short, long, env = "BLOCK_SIZE", default_value_t = 16384)]
    block_size: usize,

    /// Số gói UDP được phép đang chờ ACK đồng thời
    #[arg(long, env = "WINDOW_SIZE", default_value_t = 32)]
    window_size: usize,

    /// Hiển thị tiến trình upload dạng log dòng mới
    #[arg(long, env = "LOG_PROGRESS", default_value_t = false)]
    log_progress: bool,

    /// Mật khẩu bảo mật để tải xuống file (mặc định không có)
    #[arg(short = 'p', long, env = "DOWNLOAD_PASSWORD")]
    password: Option<String>,
}

const MAX_RETRIES: usize = 30;
const INITIAL_ACK_TIMEOUT: Duration = Duration::from_millis(250);
const MAX_ACK_TIMEOUT: Duration = Duration::from_millis(1000);
const MAX_UDP_BLOCK_SIZE: usize = 65_000;
const SAFE_WAN_BLOCK_SIZE: usize = 1200;
const PROBE_FALLBACK_RETRIES: usize = 2;
const SOCKET_BUFFER_SIZES: &[usize] = &[2 * 1024 * 1024, 1024 * 1024, 512 * 1024, 262_144, 65_536];

#[derive(Debug)]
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
        .map_err(|e| format!("Không thể phân giải địa chỉ Server: {}", e))?
        .collect();
    addrs
        .iter()
        .copied()
        .find(|addr| addr.is_ipv4())
        .or_else(|| addrs.into_iter().next())
        .ok_or_else(|| "Không tìm thấy địa chỉ IP cho Server".to_string())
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
    log_progress: bool,
    in_flight: &mut BTreeMap<u64, InFlightChunk>,
    confirmed_bytes: &mut u64,
    rto: &mut Duration,
    any_ack_received: &mut bool,
    probing_mtu: &mut bool,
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

        let acked_bytes = start_offset.saturating_add(*confirmed_bytes).min(file_size);
        if log_progress {
            println!("   -> Đã ACK: {} / {}", acked_bytes, file_size);
        } else if file_size > 0 {
            let percent = acked_bytes as f64 / file_size as f64 * 100.0;
            print!(
                "\r   -> Đang tải lên: {}/{} bytes ({:.2}%)",
                acked_bytes, file_size, percent
            );
            let _ = std::io::Write::flush(&mut std::io::stdout());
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
    log_progress: bool,
) -> Result<(), String> {
    let mut next_offset = start_offset;
    let mut confirmed_bytes = 0u64;
    let mut effective_block_size = block_size;
    let mut probing_mtu = effective_block_size > SAFE_WAN_BLOCK_SIZE
        && file_size.saturating_sub(start_offset) > SAFE_WAN_BLOCK_SIZE as u64;
    let mut any_ack_received = false;
    let mut rto = INITIAL_ACK_TIMEOUT;

    let mut in_flight: BTreeMap<u64, InFlightChunk> = BTreeMap::new();
    let mut read_buf = vec![0u8; block_size];
    let mut ack_buf = [0u8; 1024];

    file.seek(SeekFrom::Start(start_offset))
        .map_err(|e| format!("Seek thất bại: {}", e))?;

    while next_offset < file_size || !in_flight.is_empty() {
        let active_window = if probing_mtu { 1 } else { window_size };
        while next_offset < file_size && in_flight.len() < active_window {
            let to_read = ((file_size - next_offset) as usize).min(effective_block_size);
            let n = file
                .read(&mut read_buf[..to_read])
                .map_err(|e| format!("Đọc file thất bại: {}", e))?;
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
                        "\n   -> [Cảnh báo] Gói {} bytes vượt quá giới hạn UDP hệ thống, tự động giảm về {} bytes.",
                        effective_block_size, SAFE_WAN_BLOCK_SIZE
                    );
                    effective_block_size = SAFE_WAN_BLOCK_SIZE;
                    probing_mtu = false;
                    file.seek(SeekFrom::Start(next_offset))
                        .map_err(|err| format!("Seek thất bại: {}", err))?;
                    continue;
                }
                Err(e) => return Err(format!("Gửi UDP thất bại: {}", e)),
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
                        log_progress,
                        &mut in_flight,
                        &mut confirmed_bytes,
                        &mut rto,
                        &mut any_ack_received,
                        &mut probing_mtu,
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
                                    log_progress,
                                    &mut in_flight,
                                    &mut confirmed_bytes,
                                    &mut rto,
                                    &mut any_ack_received,
                                    &mut probing_mtu,
                                );
                            }
                        }
                        Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                        Err(e) => return Err(format!("Lỗi socket nhận ACK: {}", e)),
                    }
                }
            }
            Ok(Err(e)) => return Err(format!("Lỗi socket nhận ACK: {}", e)),
            _ => {}
        }

        let now = Instant::now();
        if probing_mtu && !any_ack_received {
            if let Some(chunk) = in_flight.get(&start_offset) {
                if now.duration_since(chunk.last_sent) >= rto
                    && chunk.retries >= PROBE_FALLBACK_RETRIES
                {
                    eprintln!(
                        "\n   -> [Cảnh báo] Không nhận được ACK cho block {} bytes (khả năng mất gói phân mảnh WAN), tự động chuyển về {} bytes.",
                        effective_block_size, SAFE_WAN_BLOCK_SIZE
                    );
                    effective_block_size = SAFE_WAN_BLOCK_SIZE;
                    probing_mtu = false;
                    in_flight.clear();
                    next_offset = start_offset;
                    file.seek(SeekFrom::Start(start_offset))
                        .map_err(|e| format!("Seek thất bại: {}", e))?;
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
                        "Thất bại tại offset {} sau {} lần gửi lại",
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
                    Err(e) => return Err(format!("Gửi lại UDP thất bại: {}", e)),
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
                            .map_err(|e| format!("Gửi lại UDP thất bại: {}", e))?;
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
    if !log_progress {
        println!();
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
    Err("Không nhận được ACK kết thúc".to_string())
}

#[tokio::main]
async fn main() -> Result<(), String> {
    let args = Args::parse();

    let file_path = Path::new(&args.file);
    if !file_path.exists() {
        return Err(format!("File không tồn tại: {}", args.file));
    }

    if args.block_size == 0 || args.block_size > MAX_UDP_BLOCK_SIZE {
        return Err(format!(
            "Kích thước block phải nằm trong khoảng 1..={}",
            MAX_UDP_BLOCK_SIZE
        ));
    }

    println!("1. Đang tính toán mã băm XXH3 của file...");
    let mut file = File::open(&args.file).map_err(|e| format!("Không thể mở file: {}", e))?;
    let mut hasher = xxhash_rust::xxh3::Xxh3::new();
    let mut hash_buf = vec![0u8; 65536];
    loop {
        let n = file
            .read(&mut hash_buf)
            .map_err(|e| format!("Lỗi đọc file khi băm: {}", e))?;
        if n == 0 {
            break;
        }
        hasher.update(&hash_buf[..n]);
    }
    let hash_result = hasher.digest();
    let hash_bytes = hash_result.to_be_bytes();

    // Generate unique packet code bytes
    let packet_code_bytes = common::generate_packet_code_from_hash(&hash_bytes);
    let packet_code_str = common::bytes_to_unique_id(&packet_code_bytes);
    println!("   -> Mã gói tin (Hash ID): {}", packet_code_str);

    let file_size = file
        .metadata()
        .map_err(|e| format!("Lỗi đọc metadata: {}", e))?
        .len();
    let file_name = file_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("unknown")
        .to_string();

    let mut seek_begin = 0u64;

    // 2. HTTP Register
    let client = build_http_client();
    let register_url = format_http_register_url(&args.server_ip, args.http_port);
    println!("2. Đang đăng ký file qua HTTP API...");
    let reg_res = client
        .post(&register_url)
        .json(&serde_json::json!({
            "packet_code": packet_code_str,
            "file_name": file_name,
            "file_size": file_size,
            "password": args.password,
        }))
        .send()
        .await;

    match reg_res {
        Ok(resp) => {
            if resp.status().is_success() {
                println!("   -> Đăng ký thành công trên Server.");
                if let Ok(json) = resp.json::<serde_json::Value>().await {
                    if let Some(offset) = json.get("bytes_received").and_then(|v| v.as_u64()) {
                        if offset > 0 {
                            // Align down to block size to ensure any partially written block is completely overwritten
                            let block_size = args.block_size as u64;
                            let aligned_offset = (offset / block_size) * block_size;
                            // bytes_received is a high-water mark; with windowed/out-of-order UDP, rewind one full window to fill possible holes after an interrupted upload.
                            let aligned_offset = aligned_offset
                                .saturating_sub((args.window_size.max(1) as u64) * block_size)
                                .min(file_size);
                            if aligned_offset > 0 {
                                println!("   -> Phát hiện tệp tải lên dang dở. Sẽ tiếp tục truyền từ byte thứ {} (làm tròn từ {}, {:.2}%)", aligned_offset, offset, (aligned_offset as f64 / file_size as f64) * 100.0);
                                seek_begin = aligned_offset;
                            } else {
                                println!("   -> Phát hiện tệp tải lên dang dở nhưng nhỏ hơn kích thước block ({} bytes). Sẽ tải lên lại từ đầu.", offset);
                            }
                        }
                    }
                }
            } else {
                eprintln!(
                    "   -> [Cảnh báo] Đăng ký HTTP không thành công: Code {}",
                    resp.status()
                );
            }
        }
        Err(e) => {
            eprintln!("   -> [Cảnh báo] Lỗi kết nối HTTP đăng ký: {}. Sẽ truyền trực tiếp qua UDP từ byte 0.", e);
        }
    }

    // 3. Bind local UDP socket and start upload
    let server_udp_addr = resolve_server_addr(&args.server_ip, args.udp_port).await?;

    let udp_socket = bind_configured_udp_socket(server_udp_addr)
        .map_err(|e| format!("Không thể bind cổng UDP local: {}", e))?;

    println!(
        "3. Bắt đầu truyền dữ liệu qua UDP (window = {})...",
        args.window_size.max(1)
    );
    send_windowed_file(
        &udp_socket,
        server_udp_addr,
        &mut file,
        &packet_code_bytes,
        seek_begin,
        file_size,
        args.block_size,
        args.window_size.max(1),
        args.log_progress,
    )
    .await?;

    println!("4. Gửi tín hiệu hoàn thành (Trạng thái kết thúc)...");
    send_end_with_retry(&udp_socket, server_udp_addr, &packet_code_bytes, file_size).await?;

    println!(
        "🎉 Tải file lên thành công! Mã Hash ID: {}",
        packet_code_str
    );
    Ok(())
}
