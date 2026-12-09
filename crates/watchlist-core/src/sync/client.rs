//! Sync client: pair with a peer and push/pull a vault.

use std::collections::HashSet;
use std::time::Duration;

use chrono::Utc;
use reqwest::{Client, StatusCode};
use serde_json::Value;
use uuid::Uuid;

use crate::config::{Peer, SyncBase};
use crate::covers::image::{sha256_hex, thumbnail_from_main};
use crate::vault::Tombstone;

use super::{
    EffectiveState, Manifest, ManifestEntry, PairRequest, PairResponse, SyncError, SyncHost,
    SyncReport, apply_remote_entry, apply_remote_tombstone, diff, effective_states,
    normalize_addr,
};

pub async fn pair_with(
    host: &SyncHost,
    addr: &str,
    code: &str,
    local_sync_port: u16,
) -> Result<Peer, SyncError> {
    let addr = normalize_addr(addr)?;
    let device = host.device().await;
    let client = client()?;
    let response = client
        .post(format!("http://{addr}/pair"))
        .json(&PairRequest {
            code: code.trim().to_string(),
            device_id: device.id.clone(),
            device_name: device.name.clone(),
            sync_port: local_sync_port,
        })
        .send()
        .await?;
    if !response.status().is_success() {
        return Err(SyncError::Pairing(server_error(response).await));
    }
    let pair: PairResponse = response.json().await?;
    let peer = Peer {
        id: pair.device.id,
        name: pair.device.name,
        addr: Some(addr),
        token: pair.token,
        paired_at: Utc::now(),
        last_sync: None,
    };
    host.upsert_peer(peer.clone()).await?;
    Ok(peer)
}

pub async fn sync_all(host: &SyncHost) -> Vec<SyncReport> {
    let peers = host.peers().await;
    let mut reports = Vec::new();
    for peer in peers {
        reports.push(sync_peer(host, &peer).await);
    }
    reports
}

pub async fn sync_peer(host: &SyncHost, peer: &Peer) -> SyncReport {
    let started_at = Utc::now();
    let mut report = SyncReport {
        peer_id: peer.id.clone(),
        peer_name: peer.name.clone(),
        pulled: 0,
        pushed: 0,
        deleted: 0,
        conflicts: 0,
        errors: Vec::new(),
        started_at,
        finished_at: started_at,
    };

    let result = sync_inner(host, peer, &mut report).await;
    if let Err(error) = result {
        report.errors.push(error.to_string());
    }
    report.finished_at = Utc::now();
    let _ = host.config.append_sync_log(&report.log_entry());
    if report.errors.is_empty() {
        host.update_last_sync(&peer.id, report.finished_at).await;
    }
    report
}

async fn sync_inner(
    host: &SyncHost,
    peer: &Peer,
    report: &mut SyncReport,
) -> Result<(), SyncError> {
    let addr = peer.addr.clone().ok_or(SyncError::NoAddress)?;
    let base_url = format!("http://{addr}");
    let client = client()?;
    let mut base = host.base_for(&peer.id).await?;
    if base.peer_id.is_empty() {
        base.peer_id = peer.id.clone();
    }

    let local_manifest = {
        let device = host.device().await;
        let vault = host.vault.lock().await;
        Manifest::build(&vault, &device)?
    };
    let remote_manifest = fetch_manifest(&client, &base_url, &peer.token).await?;
    if remote_manifest.protocol > super::PROTOCOL_VERSION {
        return Err(SyncError::Protocol(format!(
            "{} speaks a newer sync protocol ({})",
            peer.name, remote_manifest.protocol
        )));
    }
    let diff = diff(&local_manifest, &remote_manifest);

    for hash in &diff.pull_covers {
        if let Err(error) = pull_cover(host, &client, &base_url, peer, hash).await {
            report.errors.push(format!("pull cover: {error}"));
        }
    }

    for remote_entry in &diff.pull_entries {
        match pull_entry(host, &client, &base_url, peer, remote_entry, &base).await {
            Ok(outcome) => {
                if outcome.applied {
                    report.pulled += 1;
                }
                if outcome.conflict_copy.is_some() {
                    report.conflicts += 1;
                }
            }
            Err(error) => report.errors.push(format!(
                "pull {}: {error}",
                remote_entry.id
            )),
        }
    }

    for tombstone in &diff.pull_tombstones {
        let had_local = {
            let vault = host.vault.lock().await;
            vault.load_fast(tombstone.id).ok().flatten().is_some()
        };
        match pull_tombstone(host, peer, tombstone, &base).await {
            Ok(outcome) => {
                if outcome.applied && had_local {
                    report.deleted += 1;
                }
                if outcome.conflict_copy.is_some() {
                    report.conflicts += 1;
                }
            }
            Err(error) => report
                .errors
                .push(format!("delete {}: {error}", tombstone.id)),
        }
    }

    // Pulls apply entries one by one without rewriting index.md or sweeping
    // covers; do both once for the whole batch.
    if report.pulled + report.deleted + report.conflicts > 0 {
        let vault = host.vault.lock().await;
        if report.deleted > 0 {
            let _ = vault.cleanup_covers();
        }
        let _ = vault.rewrite_index();
    }

    for hash in &diff.push_covers {
        if let Err(error) = push_cover(host, &client, &base_url, peer, hash).await {
            report.errors.push(format!("push cover: {error}"));
        }
    }

    for entry in &diff.push_entries {
        match push_entry(host, &client, &base_url, peer, entry, &base).await {
            Ok(outcome) => {
                if outcome.applied {
                    report.pushed += 1;
                }
                if outcome.conflict_copy.is_some() {
                    report.conflicts += 1;
                }
            }
            Err(error) => report.errors.push(format!("push {}: {error}", entry.id)),
        }
    }

    for tombstone in &diff.push_tombstones {
        match push_tombstone(&client, &base_url, peer, tombstone, &base).await {
            Ok(outcome) => {
                if outcome.applied {
                    report.deleted += 1;
                }
                if outcome.conflict_copy.is_some() {
                    report.conflicts += 1;
                }
            }
            Err(error) => report
                .errors
                .push(format!("push delete {}: {error}", tombstone.id)),
        }
    }

    // Base hashes describe what both sides agree on *after* this sync, so a
    // device that pulled an entry can edit and push it back without a spurious
    // conflict copy.
    let final_local = {
        let device = host.device().await;
        let vault = host.vault.lock().await;
        Manifest::build(&vault, &device)?
    };
    if let Ok(final_remote) = fetch_manifest(&client, &base_url, &peer.token).await {
        refresh_base(&mut base, &final_local, &final_remote)?;
        host.save_base(&base).await?;
    }

    Ok(())
}

async fn pull_entry(
    host: &SyncHost,
    client: &Client,
    base_url: &str,
    peer: &Peer,
    remote: &ManifestEntry,
    base: &SyncBase,
) -> Result<super::ApplyOutcome, SyncError> {
    let response = client
        .get(format!("{base_url}/entry/{}", remote.id))
        .bearer_auth(&peer.token)
        .send()
        .await?;
    if !response.status().is_success() {
        return Err(SyncError::Protocol(server_error(response).await));
    }
    let content = response.text().await?;
    if sha256_hex(content.as_bytes()) != remote.content_hash {
        return Err(SyncError::Protocol("remote entry hash did not verify".into()));
    }
    let base_hash = base.entries.get(&remote.id.to_string()).map(String::as_str);
    let vault = host.vault.lock().await;
    apply_remote_entry(&vault, &peer.id, remote, &content, base_hash)
}

async fn pull_tombstone(
    host: &SyncHost,
    peer: &Peer,
    tombstone: &Tombstone,
    base: &SyncBase,
) -> Result<super::ApplyOutcome, SyncError> {
    let base_hash = base
        .entries
        .get(&tombstone.id.to_string())
        .map(String::as_str);
    let vault = host.vault.lock().await;
    apply_remote_tombstone(&vault, &peer.id, tombstone, base_hash)
}

async fn pull_cover(
    host: &SyncHost,
    client: &Client,
    base_url: &str,
    peer: &Peer,
    hash: &str,
) -> Result<(), SyncError> {
    {
        let vault = host.vault.lock().await;
        if vault.cover_abs_path(hash, false)?.exists() {
            return Ok(());
        }
    }
    let response = client
        .get(format!("{base_url}/cover/{hash}"))
        .bearer_auth(&peer.token)
        .send()
        .await?;
    if !response.status().is_success() {
        return Err(SyncError::Protocol(server_error(response).await));
    }
    let bytes = response.bytes().await?.to_vec();
    if sha256_hex(&bytes) != hash {
        return Err(SyncError::Protocol("cover hash did not verify".into()));
    }
    let thumb = thumbnail_from_main(&bytes)
        .map_err(|error| SyncError::Protocol(format!("thumbnail: {error}")))?;
    let vault = host.vault.lock().await;
    vault.write_cover(hash, &bytes, Some(&thumb))?;
    Ok(())
}

async fn push_entry(
    host: &SyncHost,
    client: &Client,
    base_url: &str,
    peer: &Peer,
    entry: &ManifestEntry,
    base: &SyncBase,
) -> Result<super::ApplyOutcome, SyncError> {
    let content = {
        let vault = host.vault.lock().await;
        vault.read_entry_content(entry.id)?.ok_or_else(|| {
            SyncError::Invalid(format!("local entry {} disappeared", entry.id))
        })?
    };
    if sha256_hex(content.as_bytes()) != entry.content_hash {
        return Err(SyncError::Protocol(
            "local entry changed while syncing; retry".into(),
        ));
    }
    let mut request = client
        .put(format!("{base_url}/entry/{}", entry.id))
        .bearer_auth(&peer.token)
        .body(content);
    if let Some(base_hash) = base.entries.get(&entry.id.to_string()) {
        request = request.query(&[("base", base_hash)]);
    }
    let response = request.send().await?;
    if !response.status().is_success() {
        return Err(SyncError::Protocol(server_error(response).await));
    }
    Ok(response.json().await?)
}

async fn push_tombstone(
    client: &Client,
    base_url: &str,
    peer: &Peer,
    tombstone: &Tombstone,
    base: &SyncBase,
) -> Result<super::ApplyOutcome, SyncError> {
    let mut request = client
        .put(format!("{base_url}/tombstone/{}", tombstone.id))
        .bearer_auth(&peer.token)
        .json(tombstone);
    if let Some(base_hash) = base.entries.get(&tombstone.id.to_string()) {
        request = request.query(&[("base", base_hash)]);
    }
    let response = request.send().await?;
    if !response.status().is_success() {
        return Err(SyncError::Protocol(server_error(response).await));
    }
    Ok(response.json().await?)
}

async fn push_cover(
    host: &SyncHost,
    client: &Client,
    base_url: &str,
    peer: &Peer,
    hash: &str,
) -> Result<(), SyncError> {
    let bytes = {
        let vault = host.vault.lock().await;
        vault.read_cover(hash, false)?
    };
    let response = client
        .put(format!("{base_url}/cover/{hash}"))
        .bearer_auth(&peer.token)
        .header(reqwest::header::CONTENT_TYPE, "image/jpeg")
        .body(bytes)
        .send()
        .await?;
    if !response.status().is_success() {
        return Err(SyncError::Protocol(server_error(response).await));
    }
    Ok(())
}

async fn fetch_manifest(
    client: &Client,
    base_url: &str,
    token: &str,
) -> Result<Manifest, SyncError> {
    let response = client
        .get(format!("{base_url}/manifest"))
        .bearer_auth(token)
        .send()
        .await?;
    if !response.status().is_success() {
        return Err(SyncError::Protocol(server_error(response).await));
    }
    Ok(response.json().await?)
}

fn refresh_base(
    base: &mut SyncBase,
    local: &Manifest,
    remote: &Manifest,
) -> Result<(), SyncError> {
    let local_states = effective_states(local);
    let remote_states = effective_states(remote);
    let ids: HashSet<Uuid> = local_states.keys().chain(remote_states.keys()).copied().collect();
    for id in ids {
        let key = id.to_string();
        match (local_states.get(&id), remote_states.get(&id)) {
            (Some(EffectiveState::Entry(local)), Some(EffectiveState::Entry(remote)))
                if local.content_hash == remote.content_hash =>
            {
                base.entries.insert(key, local.content_hash.clone());
            }
            (Some(EffectiveState::Tombstone(_)), Some(EffectiveState::Tombstone(_)))
            | (None, Some(EffectiveState::Tombstone(_)))
            | (Some(EffectiveState::Tombstone(_)), None) => {
                base.entries.remove(&key);
            }
            _ => {}
        }
    }
    base.updated_at = Some(Utc::now());
    Ok(())
}

async fn server_error(response: reqwest::Response) -> String {
    let status = response.status();
    if status == StatusCode::UNAUTHORIZED {
        return "the peer rejected the sync token; pair again".into();
    }
    let text = response.text().await.unwrap_or_default();
    serde_json::from_str::<Value>(&text)
        .ok()
        .and_then(|json| {
            json.get("error")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .unwrap_or_else(|| format!("peer returned {status}"))
}

fn client() -> Result<Client, SyncError> {
    Ok(Client::builder()
        .user_agent(crate::covers::providers::USER_AGENT)
        .timeout(Duration::from_secs(120))
        .build()?)
}
