//! UDP broadcast discovery for nearby Watchlist devices.

use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use tokio::net::UdpSocket;
use tokio::sync::{Mutex, RwLock};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use crate::config::Device;

use super::{DiscoveredPeer, SyncError};

pub const DISCOVERY_PORT: u16 = 47825;
const APP_TAG: &str = "watchlist";
const PROTOCOL: u8 = 1;
const STALE_AFTER: chrono::Duration = chrono::Duration::seconds(15);

#[derive(Debug, Serialize, Deserialize)]
struct Beacon {
    app: String,
    v: u8,
    device_id: String,
    name: String,
    port: u16,
}

pub struct DiscoveryHandle {
    seen: Arc<Mutex<HashMap<String, DiscoveredPeer>>>,
    shutdown: CancellationToken,
    task: JoinHandle<()>,
}

impl DiscoveryHandle {
    pub async fn list(&self) -> Vec<DiscoveredPeer> {
        let now = Utc::now();
        let seen = self.seen.lock().await;
        let mut peers: Vec<DiscoveredPeer> = seen
            .values()
            .filter(|peer| now.signed_duration_since(peer.last_seen) < STALE_AFTER)
            .cloned()
            .collect();
        peers.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        peers
    }

    pub async fn stop(self) {
        self.shutdown.cancel();
        let _ = self.task.await;
    }
}

pub fn start_discovery(
    device: Arc<RwLock<Device>>,
    server_port: Arc<AtomicU16>,
) -> Result<DiscoveryHandle, SyncError> {
    let seen = Arc::new(Mutex::new(HashMap::new()));
    let shutdown = CancellationToken::new();
    let token = shutdown.clone();
    let seen_task = seen.clone();

    let task = tokio::spawn(async move {
        let socket = match UdpSocket::bind(("0.0.0.0", DISCOVERY_PORT)).await {
            Ok(socket) => socket,
            Err(error) => {
                eprintln!("discovery could not bind UDP {DISCOVERY_PORT}: {error}");
                return;
            }
        };
        let _ = socket.set_broadcast(true);
        let mut buffer = vec![0u8; 2048];
        let mut interval = tokio::time::interval(Duration::from_secs(3));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

        loop {
            tokio::select! {
                _ = token.cancelled() => break,
                _ = interval.tick() => {
                    let port = server_port.load(Ordering::Relaxed);
                    if port == 0 {
                        continue;
                    }
                    let device = device.read().await.clone();
                    let beacon = Beacon {
                        app: APP_TAG.into(),
                        v: PROTOCOL,
                        device_id: device.id,
                        name: device.name,
                        port,
                    };
                    if let Ok(json) = serde_json::to_vec(&beacon) {
                        let _ = socket
                            .send_to(&json, SocketAddr::from((Ipv4Addr::BROADCAST, DISCOVERY_PORT)))
                            .await;
                    }
                }
                result = socket.recv_from(&mut buffer) => {
                    let Ok((length, source)) = result else {
                        continue;
                    };
                    let Ok(beacon) = serde_json::from_slice::<Beacon>(&buffer[..length]) else {
                        continue;
                    };
                    if beacon.app != APP_TAG || beacon.v != PROTOCOL || beacon.port == 0 {
                        continue;
                    }
                    let local = device.read().await;
                    if beacon.device_id == local.id {
                        continue;
                    }
                    drop(local);
                    let peer = DiscoveredPeer {
                        id: beacon.device_id.clone(),
                        name: beacon.name,
                        addr: format!("{}:{}", source.ip(), beacon.port),
                        last_seen: Utc::now(),
                    };
                    let mut seen = seen_task.lock().await;
                    seen.insert(beacon.device_id, peer);
                    seen.retain(|_, peer| {
                        Utc::now().signed_duration_since(peer.last_seen) < STALE_AFTER * 4
                    });
                }
            }
        }
    });

    Ok(DiscoveryHandle {
        seen,
        shutdown,
        task,
    })
}

