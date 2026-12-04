//! 局域网设备发现：以本机真实网卡的局域网网段为准，通过系统 ARP 表列出在线设备。

use std::fs;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::error::{AppError, AppResult};

const CONNECT_TIMEOUT_MS: u64 = 80;
const WORKERS: usize = 64;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LanScanResult {
    pub local_ip: String,
    pub subnet: String,
    /// 探测到响应的设备 IP（不含本机）
    pub devices: Vec<String>,
    pub scanned: usize,
    pub elapsed_ms: u128,
}

/// 只认 RFC1918 私有网段，排除回环、链路本地以及 198.18.0.0/15 这类代理 / VPN 虚拟网卡段。
fn is_lan_ipv4(ip: Ipv4Addr) -> bool {
    let [a, b, _, _] = ip.octets();
    a == 10 || (a == 192 && b == 168) || (a == 172 && (16..=31).contains(&b))
}

/// 取本机真实网卡上的局域网 IPv4；192.168.x.x 优先。
fn detect_lan_ipv4() -> AppResult<Ipv4Addr> {
    let interfaces = if_addrs::get_if_addrs()
        .map_err(|error| AppError::internal(format!("读取网卡失败：{error}")))?;

    let mut candidates: Vec<Ipv4Addr> = interfaces
        .into_iter()
        .filter_map(|interface| match interface.addr.ip() {
            IpAddr::V4(ip) if is_lan_ipv4(ip) => Some(ip),
            _ => None,
        })
        .collect();

    candidates.sort_by_key(|ip| {
        let [a, b, _, _] = ip.octets();
        (!(a == 192 && b == 168), ip.octets())
    });

    candidates.first().copied().ok_or_else(|| {
        AppError::internal("未在网卡中找到局域网 IPv4（192.168.x.x / 10.x.x.x / 172.16-31.x.x）")
    })
}

/// 向目标发包以触发系统学习其 MAC 地址（ARP）。
fn wake(ip: Ipv4Addr) {
    let addr = SocketAddr::new(IpAddr::V4(ip), 80);
    let _ = TcpStream::connect_timeout(&addr, Duration::from_millis(CONNECT_TIMEOUT_MS));
}

fn is_mac(token: &str) -> bool {
    let normalized = token.replace('-', ":");
    let parts: Vec<&str> = normalized.split(':').collect();
    parts.len() == 6
        && parts
            .iter()
            .all(|part| part.len() == 2 && part.chars().all(|c| c.is_ascii_hexdigit()))
}

/// 从 `arp -a` / `/proc/net/arp` 的一行里提取有真实 MAC 的 IPv4。
fn parse_arp_line(line: &str) -> Option<Ipv4Addr> {
    let tokens: Vec<&str> = line.split_whitespace().collect();
    if tokens.len() < 2 {
        return None;
    }
    let ip = tokens[0]
        .trim_matches(|c| c == '(' || c == ')')
        .parse::<Ipv4Addr>()
        .ok()?;
    let mac = tokens.iter().skip(1).find(|token| is_mac(token))?;
    let normalized = mac.replace('-', ":").to_ascii_lowercase();
    if normalized == "00:00:00:00:00:00"
        || normalized.starts_with("01:00:5e")
        || normalized.starts_with("33:33:")
    {
        return None;
    }
    Some(ip)
}

/// 读取系统 ARP 表，得到真正有 MAC 地址的设备。
fn arp_devices() -> Vec<Ipv4Addr> {
    let text = if cfg!(target_os = "linux") {
        fs::read_to_string("/proc/net/arp").unwrap_or_default()
    } else {
        Command::new("arp")
            .arg("-a")
            .output()
            .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
            .unwrap_or_default()
    };
    text.lines().filter_map(parse_arp_line).collect()
}

#[tauri::command]
pub fn scan_lan_devices() -> AppResult<LanScanResult> {
    let started = Instant::now();
    let local_ip = detect_lan_ipv4()?;
    let [a, b, c, _] = local_ip.octets();

    let hosts = Arc::new(
        (1..=254)
            .map(|last| Ipv4Addr::new(a, b, c, last))
            .collect::<Vec<_>>(),
    );
    let next = Arc::new(AtomicUsize::new(0));

    // 先并发向整个网段发包，让系统把在线设备的 MAC 写进 ARP 表
    let mut workers = Vec::new();
    for _ in 0..WORKERS {
        let hosts = Arc::clone(&hosts);
        let next = Arc::clone(&next);
        workers.push(thread::spawn(move || loop {
            let index = next.fetch_add(1, Ordering::Relaxed);
            let Some(&ip) = hosts.get(index) else {
                break;
            };
            if ip != local_ip {
                wake(ip);
            }
        }));
    }
    for worker in workers {
        let _ = worker.join();
    }

    // ARP 表中有 MAC 的才是真实设备；虚拟网卡段不会产生这些条目
    let mut devices: Vec<String> = arp_devices()
        .into_iter()
        .filter(|ip| {
            let [x, y, z, _] = ip.octets();
            *ip != local_ip && x == a && y == b && z == c
        })
        .map(|ip| ip.to_string())
        .collect();
    devices.sort_by_key(|ip| ip.parse::<Ipv4Addr>().unwrap_or(Ipv4Addr::UNSPECIFIED));

    Ok(LanScanResult {
        local_ip: local_ip.to_string(),
        subnet: format!("{a}.{b}.{c}.0/24"),
        devices,
        scanned: hosts.len(),
        elapsed_ms: started.elapsed().as_millis(),
    })
}
