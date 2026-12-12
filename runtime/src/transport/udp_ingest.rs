//! High-speed Local UDP Binary Ingest (`GB2B`) for zero-latency Python / C++ / TouchDesigner streaming.

use std::sync::Arc;
use std::time::Duration;

use tokio::net::UdpSocket;
use tracing::{info, warn};

use crate::engine::app::AppState;
use crate::protocol::handle_gb2b_packet;

pub async fn run_udp_ingest(port: u16, app: Arc<AppState>) {
    let bind_addr = format!("0.0.0.0:{port}");
    let sock = match UdpSocket::bind(&bind_addr).await {
        Ok(s) => s,
        Err(e) => {
            warn!("UDP ingest bind {bind_addr} failed: {e}");
            return;
        }
    };
    info!("UDP GB2B ingest listening on {bind_addr}");
    // 64 KiB buffer handles full 256x128 RGB or compressed JPEG equirect datagrams
    let mut buf = vec![0u8; 65536];
    loop {
        match sock.recv_from(&mut buf).await {
            Ok((n, _from)) => {
                if handle_gb2b_packet(&app, None, &buf[..n]).is_ok() {
                    if let Ok(h) = app.resolve_device(None) {
                        h.wake_render();
                    }
                }
            }
            Err(e) => {
                warn!("UDP ingest recv: {e}");
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }
    }
}
