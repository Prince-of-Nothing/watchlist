use std::io::Cursor;
use std::sync::Arc;
use std::time::{Duration, Instant};

use image::{ImageFormat, Rgba, RgbaImage};
use tempfile::TempDir;
use tokio::sync::Mutex;
use watchlist_core::config::{ConfigStore, Device};
use watchlist_core::covers::CoverStore;
use watchlist_core::model::{EntryDraft, Status};
use watchlist_core::sync::client::{pair_with, sync_peer};
use watchlist_core::sync::server::start_server_on;
use watchlist_core::sync::{SyncHost, SyncReport};
use watchlist_core::vault::{HashCache, Vault};

struct TestNode {
    _temp: TempDir,
    _config_temp: TempDir,
    host: SyncHost,
}

fn png(color: Rgba<u8>) -> Vec<u8> {
    let image = RgbaImage::from_pixel(900, 1200, color);
    let mut bytes = Vec::new();
    image::DynamicImage::ImageRgba8(image)
        .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
        .unwrap();
    bytes
}

fn node(name: &str) -> TestNode {
    let temp = tempfile::tempdir().unwrap();
    let config_temp = tempfile::tempdir().unwrap();
    let vault = Vault::open(temp.path().to_path_buf(), format!("device-{name}")).unwrap();
    let config = Arc::new(ConfigStore::new(config_temp.path().to_path_buf()).unwrap());
    let device = Device {
        id: format!("device-{name}"),
        name: name.into(),
    };
    let host = SyncHost::new(
        Arc::new(Mutex::new(vault)),
        config,
        device,
        Vec::new(),
        Arc::new(Mutex::new(HashCache::default())),
    );
    TestNode {
        _temp: temp,
        _config_temp: config_temp,
        host,
    }
}

async fn add_entry(host: &SyncHost, title: &str, cover: Option<Vec<u8>>) -> uuid::Uuid {
    let device_id = {
        let vault = host.vault.lock().await;
        vault.device_id().to_string()
    };
    let entry = {
        let vault = host.vault.lock().await;
        vault
            .create(
                EntryDraft {
                    title: title.into(),
                    kind: "film".into(),
                    category: "Test".into(),
                    status: Status::Planned,
                    ..EntryDraft::default()
                },
                &device_id,
            )
            .unwrap()
    };
    if let Some(cover) = cover {
        let vault = host.vault.lock().await;
        let store = CoverStore::new(&vault, reqwest::Client::new());
        store.set_from_bytes(entry.id, &cover, None).unwrap();
    }
    entry.id
}

async fn entry_titles(host: &SyncHost) -> Vec<String> {
    let vault = host.vault.lock().await;
    vault
        .scan()
        .unwrap()
        .entries
        .into_iter()
        .map(|entry| entry.title)
        .collect()
}

fn assert_clean(report: &SyncReport) {
    assert!(report.errors.is_empty(), "sync errors: {:?}", report.errors);
}

#[tokio::test(flavor = "multi_thread")]
async fn pairs_syncs_covers_conflicts_and_deletes() {
    let node_a = node("A");
    let node_b = node("B");

    let a1 = add_entry(&node_a.host, "Alien", Some(png(Rgba([180, 30, 20, 255])))).await;
    let b1 = add_entry(&node_b.host, "Brazil", None).await;

    let server = start_server_on(node_a.host.clone(), "127.0.0.1:0")
        .await
        .unwrap();
    let addr = server.addr.to_string();

    let session = node_a.host.begin_pairing().await;

    let wrong = pair_with(&node_b.host, &addr, "000000", 0).await;
    assert!(wrong.is_err());

    let peer_a = pair_with(&node_b.host, &addr, &session.code, 0)
        .await
        .unwrap();
    assert_eq!(peer_a.name, "A");

    let report = sync_peer(&node_b.host, &peer_a).await;
    assert_clean(&report);
    assert_eq!(report.pulled, 1);
    assert_eq!(report.pushed, 1);

    let mut titles = entry_titles(&node_a.host).await;
    titles.sort();
    assert_eq!(titles, vec!["Alien", "Brazil"]);
    titles = entry_titles(&node_b.host).await;
    titles.sort();
    assert_eq!(titles, vec!["Alien", "Brazil"]);

    {
        let vault = node_b.host.vault.lock().await;
        let entry = vault.load(a1).unwrap();
        let cover = entry.cover.expect("cover copied");
        assert!(vault.root().join(cover).exists());
    }

    {
        let vault = node_a.host.vault.lock().await;
        let mut entry = vault.load(a1).unwrap();
        entry.notes = "A version".into();
        entry.edited_by("device-A");
        vault.save(&mut entry).unwrap();
    }
    tokio::time::sleep(Duration::from_millis(10)).await;
    {
        let vault = node_b.host.vault.lock().await;
        let mut entry = vault.load(a1).unwrap();
        entry.notes = "B version".into();
        entry.edited_by("device-B");
        vault.save(&mut entry).unwrap();
    }

    let report = sync_peer(&node_b.host, &peer_a).await;
    assert_clean(&report);
    assert!(report.conflicts >= 1);
    {
        let vault = node_a.host.vault.lock().await;
        assert_eq!(vault.load(a1).unwrap().notes, "B version");
        let conflicts = std::fs::read_dir(vault.root().join("conflicts"))
            .unwrap()
            .flatten()
            .map(|entry| std::fs::read_to_string(entry.path()).unwrap())
            .collect::<Vec<_>>();
        assert!(
            conflicts.iter().any(|copy| copy.contains("A version")),
            "conflict copy missing: {conflicts:?}"
        );
    }

    {
        let vault = node_b.host.vault.lock().await;
        vault.delete(b1).unwrap();
    }
    let report = sync_peer(&node_b.host, &peer_a).await;
    assert_clean(&report);
    assert!(report.deleted >= 1);
    {
        let vault = node_a.host.vault.lock().await;
        let scan = vault.scan().unwrap();
        assert!(!scan.entries.iter().any(|entry| entry.title == "Brazil"));
        assert!(vault.tombstones().unwrap().iter().any(|tombstone| tombstone.id == b1));
    }

    server.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn server_enforces_auth_and_input_validation() {
    let node_a = node("A");
    let node_b = node("B");
    let server = start_server_on(node_a.host.clone(), "127.0.0.1:0")
        .await
        .unwrap();
    let base = format!("http://{}", server.addr);
    let client = reqwest::Client::new();

    let health = client
        .get(format!("{base}/health"))
        .send()
        .await
        .unwrap();
    assert_eq!(health.status(), reqwest::StatusCode::OK);
    let health: serde_json::Value = health.json().await.unwrap();
    assert_eq!(health["pairingActive"], false);

    for url in ["/manifest", "/entry/not-a-uuid", "/cover/deadbeef"] {
        let response = client.get(format!("{base}{url}")).send().await.unwrap();
        assert_eq!(
            response.status(),
            reqwest::StatusCode::UNAUTHORIZED,
            "{url} without a token"
        );
        let response = client
            .get(format!("{base}{url}"))
            .bearer_auth("not-a-real-token")
            .send()
            .await
            .unwrap();
        assert_eq!(
            response.status(),
            reqwest::StatusCode::UNAUTHORIZED,
            "{url} with a bad token"
        );
    }

    let session = node_a.host.begin_pairing().await;
    let peer = pair_with(&node_b.host, &server.addr.to_string(), &session.code, 0)
        .await
        .unwrap();

    let response = client
        .get(format!("{base}/manifest"))
        .bearer_auth(&peer.token)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), reqwest::StatusCode::OK);
    let manifest: serde_json::Value = response.json().await.unwrap();
    assert!(manifest["entries"].is_array(), "manifest shape: {manifest}");
    assert_eq!(manifest["deviceId"], "device-A");

    let response = client
        .get(format!("{base}/entry/not-a-uuid"))
        .bearer_auth(&peer.token)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), reqwest::StatusCode::BAD_REQUEST);

    // A cover whose bytes do not hash to its URL name must be refused.
    let response = client
        .put(format!("{base}/cover/{}", "0".repeat(64)))
        .bearer_auth(&peer.token)
        .body(vec![1u8, 2, 3])
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), reqwest::StatusCode::BAD_REQUEST);

    let response = client
        .post(format!("{base}/pair"))
        .json(&serde_json::json!({
            "code": "000000",
            "deviceId": "device-A",
            "deviceName": "A",
            "syncPort": 0,
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), reqwest::StatusCode::BAD_REQUEST);

    server.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn pairing_locks_after_five_wrong_codes_and_recovers() {
    let node_a = node("A");
    let node_b = node("B");
    let server = start_server_on(node_a.host.clone(), "127.0.0.1:0")
        .await
        .unwrap();
    let base = format!("http://{}", server.addr);
    let client = reqwest::Client::new();
    let session = node_a.host.begin_pairing().await;
    let wrong = if session.code == "000000" { "000001" } else { "000000" };

    for attempt in 1..=5 {
        let response = client
            .post(format!("{base}/pair"))
            .json(&serde_json::json!({
                "code": wrong,
                "deviceId": "intruder",
                "deviceName": "Intruder",
                "syncPort": 0,
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(
            response.status(),
            reqwest::StatusCode::UNAUTHORIZED,
            "attempt {attempt}"
        );
        let body: serde_json::Value = response.json().await.unwrap();
        let message = body["error"].as_str().unwrap();
        assert!(message.contains("attempt"), "attempt {attempt}: {message}");
    }

    let response = client
        .post(format!("{base}/pair"))
        .json(&serde_json::json!({
            "code": wrong,
            "deviceId": "intruder",
            "deviceName": "Intruder",
            "syncPort": 0,
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), reqwest::StatusCode::FORBIDDEN);
    let body: serde_json::Value = response.json().await.unwrap();
    assert!(body["error"].as_str().unwrap().contains("not open"));

    // A locked-out session must not prevent a fresh, valid pairing.
    let session = node_a.host.begin_pairing().await;
    let peer = pair_with(&node_b.host, &server.addr.to_string(), &session.code, 0)
        .await
        .unwrap();
    assert_eq!(peer.name, "A");
    assert!(
        node_a
            .host
            .peers()
            .await
            .iter()
            .any(|stored| stored.id == "device-B"),
        "server did not remember the paired device"
    );

    server.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn syncs_large_vault_within_budget() {
    const COUNT: usize = 400;
    const EDITED: usize = 50;

    let node_a = node("A");
    let node_b = node("B");
    let create_start = Instant::now();
    for index in 0..COUNT {
        add_entry(&node_a.host, &format!("Stress {index:04}"), None).await;
    }
    let create_elapsed = create_start.elapsed();
    println!("created {COUNT} entries in {create_elapsed:?}");

    let server = start_server_on(node_a.host.clone(), "127.0.0.1:0")
        .await
        .unwrap();
    let session = node_a.host.begin_pairing().await;
    let peer = pair_with(&node_b.host, &server.addr.to_string(), &session.code, 0)
        .await
        .unwrap();

    let sync_start = Instant::now();
    let report = sync_peer(&node_b.host, &peer).await;
    let sync_elapsed = sync_start.elapsed();
    assert_clean(&report);
    assert_eq!(report.pulled, COUNT);
    assert_eq!(report.pushed, 0);
    println!("first sync of {COUNT} entries took {sync_elapsed:?}");
    assert!(
        sync_elapsed < Duration::from_secs(60),
        "initial sync took {sync_elapsed:?}"
    );
    assert_eq!(entry_titles(&node_b.host).await.len(), COUNT);

    let ids: Vec<uuid::Uuid> = {
        let vault = node_b.host.vault.lock().await;
        vault
            .scan()
            .unwrap()
            .entries
            .into_iter()
            .take(EDITED)
            .map(|entry| entry.id)
            .collect()
    };
    for id in &ids {
        let mut entry = {
            let vault = node_b.host.vault.lock().await;
            vault.load(*id).unwrap()
        };
        entry.rating = Some(8);
        entry.edited_by("device-B");
        let vault = node_b.host.vault.lock().await;
        vault.save(&mut entry).unwrap();
    }

    let push_start = Instant::now();
    let report = sync_peer(&node_b.host, &peer).await;
    let push_elapsed = push_start.elapsed();
    assert_clean(&report);
    assert_eq!(report.conflicts, 0);
    assert!(report.pushed >= EDITED, "pushed {}", report.pushed);
    println!("push sync of {EDITED} edits took {push_elapsed:?}");
    assert!(
        push_elapsed < Duration::from_secs(60),
        "push sync took {push_elapsed:?}"
    );
    {
        let vault = node_a.host.vault.lock().await;
        assert_eq!(vault.scan().unwrap().entries.len(), COUNT);
        assert_eq!(vault.load(ids[0]).unwrap().rating, Some(8));
    }

    // Push a second batch to exercise server-side batched index maintenance.
    const PUSHED: usize = 100;
    for index in 0..PUSHED {
        add_entry(&node_b.host, &format!("Push {index:04}"), None).await;
    }
    let push_start = Instant::now();
    let report = sync_peer(&node_b.host, &peer).await;
    let push_elapsed = push_start.elapsed();
    assert_clean(&report);
    assert_eq!(report.conflicts, 0);
    assert!(report.pushed >= PUSHED, "pushed {}", report.pushed);
    println!("push of {PUSHED} new entries took {push_elapsed:?}");
    assert!(
        push_elapsed < Duration::from_secs(60),
        "new-entry push took {push_elapsed:?}"
    );
    {
        let vault = node_a.host.vault.lock().await;
        assert_eq!(vault.scan().unwrap().entries.len(), COUNT + PUSHED);
        let index = std::fs::read_to_string(vault.root().join("index.md")).unwrap();
        assert!(
            index.contains("Push 0099"),
            "server index was not flushed after the push"
        );
    }

    // Delete the pushed batch on B and sync tombstones; the server must flush
    // index and cover maintenance once for the whole batch.
    let push_ids: Vec<uuid::Uuid> = {
        let vault = node_b.host.vault.lock().await;
        vault
            .scan()
            .unwrap()
            .entries
            .into_iter()
            .filter(|entry| entry.title.starts_with("Push "))
            .map(|entry| entry.id)
            .collect()
    };
    assert_eq!(push_ids.len(), PUSHED);
    for id in &push_ids {
        let vault = node_b.host.vault.lock().await;
        vault.delete(*id).unwrap();
    }
    let delete_start = Instant::now();
    let report = sync_peer(&node_b.host, &peer).await;
    let delete_elapsed = delete_start.elapsed();
    assert_clean(&report);
    assert_eq!(report.conflicts, 0);
    assert!(report.deleted >= PUSHED, "deleted {}", report.deleted);
    println!("delete sync of {PUSHED} tombstones took {delete_elapsed:?}");
    assert!(
        delete_elapsed < Duration::from_secs(60),
        "tombstone push took {delete_elapsed:?}"
    );
    {
        let vault = node_a.host.vault.lock().await;
        assert_eq!(vault.scan().unwrap().entries.len(), COUNT);
        assert!(vault.tombstones().unwrap().len() >= PUSHED);
        let index = std::fs::read_to_string(vault.root().join("index.md")).unwrap();
        assert!(
            !index.contains("Push 0099"),
            "server index kept a deleted title"
        );
    }

    server.stop().await;
}

