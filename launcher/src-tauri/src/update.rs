use crate::{Reply, async_runtime, reply};
use anyhow::{Context, Result, bail};
use serde::Serialize;
use std::{sync::LazyLock, time::Duration};

const REPO: &str = "HJY-hajiyang/VDL-FSR";

static VERSION_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r"(?i)^v?(\d+)\.(\d+)\.(\d+)(?:[-._ ]?p(\d+))?").expect("valid version regex")
});

#[derive(Serialize)]
pub struct UpdateInfo {
    has_update: bool,
    current: String,
    latest: String,
    tag: String,
    url: String,
    published_at: String,
    prerelease: bool,
}

/// 排序键：主版本、次版本、修订、阶段（正式版 1 / 测试版 0）、p 号。
fn version_key(raw: &str) -> Option<(u64, u64, u64, u8, u64)> {
    let captures = VERSION_RE.captures(raw.trim())?;
    let major = captures.get(1)?.as_str().parse().ok()?;
    let minor = captures.get(2)?.as_str().parse().ok()?;
    let patch = captures.get(3)?.as_str().parse().ok()?;
    match captures.get(4) {
        Some(p) => Some((major, minor, patch, 0, p.as_str().parse().ok()?)),
        None => Some((major, minor, patch, 1, 0)),
    }
}

fn is_prerelease(raw: &str) -> bool {
    VERSION_RE
        .captures(raw.trim())
        .is_some_and(|captures| captures.get(4).is_some())
}

fn fetch(current: &str) -> Result<UpdateInfo> {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(8))
        .user_agent(format!("VDL-FSR-Launcher/{current}"))
        .build()
        .context("could not build the update client")?;
    let response = client
        .get(format!("https://api.github.com/repos/{REPO}/releases/latest"))
        .header("Accept", "application/vnd.github+json")
        .send()
        .context("could not reach GitHub")?;
    let status = response.status();
    if !status.is_success() {
        bail!("GitHub returned HTTP {status}");
    }
    let body = response.text().context("could not read the GitHub response")?;
    let json: serde_json::Value = serde_json::from_str(&body).context("unexpected GitHub response")?;
    let text = |key: &str| {
        json.get(key)
            .and_then(|value| value.as_str())
            .unwrap_or_default()
            .to_string()
    };
    let tag = text("tag_name");
    let url = text("html_url");
    let published_at = text("published_at");
    let latest = tag.trim_start_matches(['v', 'V']).to_string();
    if latest.is_empty() || url.is_empty() {
        bail!("the latest release has no tag");
    }
    let has_update = match (version_key(&latest), version_key(current)) {
        (Some(latest_key), Some(current_key)) => latest_key > current_key,
        _ => latest != *current,
    };
    let prerelease = is_prerelease(&tag);
    Ok(UpdateInfo {
        has_update,
        current: current.to_string(),
        latest,
        tag,
        url,
        published_at,
        prerelease,
    })
}

#[tauri::command]
pub async fn check_update(current: String) -> Reply<UpdateInfo> {
    async_runtime::spawn_blocking(move || fetch(&current))
        .await
        .map_err(|error| error.to_string())
        .and_then(reply)
}
