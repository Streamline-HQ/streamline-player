use reqwest::header::{ACCEPT, USER_AGENT};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager};

#[derive(Deserialize)]
pub struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
pub struct Asset {
    name: String,
    size: u64,
    browser_download_url: String,
}

#[derive(Clone, Serialize, Debug, PartialEq)]
pub struct Update {
    pub version: String,
    pub url: String,
    pub size: u64,
}

const APK_PREFIX: &str =
    "https://github.com/Streamline-HQ/streamline-player/releases/download/android-v";

fn version(text: &str) -> Option<[u64; 3]> {
    let mut parts = text.split('.').map(|part| part.parse().ok());
    let version = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(version)
}

pub fn pick(releases: &[Release], running: &str) -> Option<Update> {
    let running = version(running)?;
    releases
        .iter()
        .filter(|release| !release.draft && !release.prerelease)
        .filter_map(|release| {
            let tag = release.tag_name.strip_prefix("android-v")?;
            let found = version(tag)?;
            let apk = release.assets.iter().find(|asset| {
                asset.name.ends_with(".apk") && asset.browser_download_url.starts_with(APK_PREFIX)
            })?;
            (found > running).then_some((found, tag, apk))
        })
        .max_by_key(|(found, ..)| *found)
        .map(|(_, tag, apk)| Update {
            version: tag.to_string(),
            url: apk.browser_download_url.clone(),
            size: apk.size,
        })
}

const RELEASES: &str =
    "https://api.github.com/repos/Streamline-HQ/streamline-player/releases?per_page=30";
const PROGRESS_GAP: Duration = Duration::from_millis(250);

/// The last update a check found.
#[derive(Default)]
pub struct Updater(Mutex<Option<Update>>);

fn found(app: &AppHandle) -> Result<Update, String> {
    let update = app.state::<Updater>().0.lock().unwrap().clone();
    update.ok_or_else(|| "no update".to_string())
}

fn apk(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app.path().app_cache_dir().map_err(|e| e.to_string())?;
    Ok(dir.join("update.apk"))
}

#[cfg(target_os = "android")]
async fn android<T: serde::de::DeserializeOwned>(
    app: &AppHandle,
    command: &str,
    args: Value,
) -> Result<T, String> {
    app.state::<tauri_plugin_player::Android<tauri::Wry>>()
        .0
        .run_mobile_plugin_async(command, args)
        .await
        .map_err(|e| e.to_string())
}

#[cfg(not(target_os = "android"))]
async fn android<T>(_: &AppHandle, _: &str, _: Value) -> Result<T, String> {
    Err("not on Android".into())
}

#[derive(Deserialize)]
struct Source {
    installer: Option<String>,
}

#[derive(Deserialize)]
struct Installed {
    status: String,
}

#[tauri::command]
pub async fn update_check(app: AppHandle) -> Result<Option<Update>, String> {
    if !cfg!(target_os = "android") || cfg!(debug_assertions) {
        return Ok(None);
    }
    let source: Source = android(&app, "installSource", json!({})).await?;
    if source.installer.as_deref() == Some("com.android.vending") {
        return Ok(None);
    }
    let http = app.state::<crate::Api>().http.clone();
    let releases: Vec<Release> = http
        .get(RELEASES)
        .header(ACCEPT, "application/vnd.github+json")
        .header(USER_AGENT, "streamline-player")
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    let update = pick(&releases, &app.package_info().version.to_string());
    // Installing kills the process, so the APK of the version now running is still in the cache.
    if update.is_none() {
        discard(&apk(&app)?);
    }
    *app.state::<Updater>().0.lock().unwrap() = update.clone();
    Ok(update)
}

/// Writes a download of `size` bytes to `to`, which exists only once all of it came: the bytes
/// land in a `.part` beside it first, so a partial file never carries the name the installer reads.
pub(crate) async fn save<B: AsRef<[u8]>, F: Future<Output = Result<Option<B>, String>>>(
    mut chunks: impl FnMut() -> F,
    to: &Path,
    size: u64,
    mut progress: impl FnMut(u64),
) -> Result<(), String> {
    let part = to.with_extension("apk.part");
    let mut file = fs::File::create(&part).map_err(|e| e.to_string())?;
    let mut bytes = 0;
    let saved = loop {
        match chunks().await {
            Err(e) => break Err(e),
            Ok(None) if bytes == size => break Ok(()),
            Ok(None) => break Err(format!("{bytes} bytes of {size}")),
            Ok(Some(chunk)) => {
                let chunk = chunk.as_ref();
                bytes += chunk.len() as u64;
                if bytes > size {
                    break Err(format!("more than {size} bytes"));
                }
                if let Err(e) = file.write_all(chunk) {
                    break Err(e.to_string());
                }
                progress(bytes);
            }
        }
    };
    drop(file);
    let saved = saved.and_then(|()| fs::rename(&part, to).map_err(|e| e.to_string()));
    if saved.is_err() {
        discard(&part);
    }
    saved
}

fn discard(file: &Path) {
    if let Err(e) = fs::remove_file(file)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        eprintln!("update: {} was not removed: {e}", file.display());
    }
}

#[tauri::command]
pub async fn update_download(app: AppHandle) -> Result<(), String> {
    let update = found(&app)?;
    let to = apk(&app)?;
    discard(&to);
    let http = app.state::<crate::Api>().http.clone();
    let response = http
        .get(&update.url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.to_string())?;
    // Shared, not borrowed by an `async ||`: rustc 1.99 cannot prove such a closure's future
    // `Send` for `#[tauri::command]` (higher-ranked lifetime error).
    let response = Arc::new(tokio::sync::Mutex::new(response));
    let mut last: Option<Instant> = None;
    save(
        || {
            let response = response.clone();
            async move {
                response
                    .lock()
                    .await
                    .chunk()
                    .await
                    .map_err(|e| e.to_string())
            }
        },
        &to,
        update.size,
        |bytes| {
            if last.is_some_and(|at| at.elapsed() < PROGRESS_GAP) {
                return;
            }
            last = Some(Instant::now());
            let progress = json!({ "bytes": bytes, "size": update.size });
            if let Err(e) = app.emit("update-progress", progress) {
                eprintln!("update: progress was not emitted: {e}");
            }
        },
    )
    .await
}

#[tauri::command]
pub async fn update_install(app: AppHandle, silent: bool) -> Result<String, String> {
    found(&app)?;
    let args = json!({ "path": apk(&app)?, "silent": silent });
    let installed: Installed = android(&app, "installUpdate", args).await?;
    Ok(installed.status)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RELEASES: &str = r#"[
        {
            "tag_name": "desktop-v9.0.0",
            "draft": false,
            "prerelease": false,
            "assets": [
                {
                    "name": "streamline-player-9.0.0.AppImage",
                    "size": 9000,
                    "browser_download_url": "https://github.com/Streamline-HQ/streamline-player/releases/download/desktop-v9.0.0/streamline-player-9.0.0.AppImage"
                }
            ]
        },
        {
            "tag_name": "android-v0.4.0",
            "draft": false,
            "prerelease": true,
            "assets": [
                {
                    "name": "streamline-player-0.4.0.apk",
                    "size": 4000,
                    "browser_download_url": "https://github.com/Streamline-HQ/streamline-player/releases/download/android-v0.4.0/streamline-player-0.4.0.apk"
                }
            ]
        },
        {
            "tag_name": "android-v0.3.1",
            "draft": true,
            "prerelease": false,
            "assets": [
                {
                    "name": "streamline-player-0.3.1.apk",
                    "size": 3100,
                    "browser_download_url": "https://github.com/Streamline-HQ/streamline-player/releases/download/android-v0.3.1/streamline-player-0.3.1.apk"
                }
            ]
        },
        {
            "tag_name": "android-v0.3.0",
            "draft": false,
            "prerelease": false,
            "assets": [
                {
                    "name": "streamline-player-0.3.0.aab",
                    "size": 3000,
                    "browser_download_url": "https://github.com/Streamline-HQ/streamline-player/releases/download/android-v0.3.0/streamline-player-0.3.0.aab"
                }
            ]
        },
        {
            "tag_name": "android-v0.2.10",
            "draft": false,
            "prerelease": false,
            "assets": [
                {
                    "name": "streamline-player-0.2.10.apk",
                    "size": 1000,
                    "browser_download_url": "https://github.com/Streamline-HQ/streamline-player/releases/download/android-v0.2.10/streamline-player-0.2.10.apk"
                },
                {
                    "name": "streamline-player-0.2.10.aab",
                    "size": 1100,
                    "browser_download_url": "https://github.com/Streamline-HQ/streamline-player/releases/download/android-v0.2.10/streamline-player-0.2.10.aab"
                }
            ]
        },
        {
            "tag_name": "android-v0.2.9",
            "draft": false,
            "prerelease": false,
            "assets": [
                {
                    "name": "streamline-player-0.2.9.apk",
                    "size": 900,
                    "browser_download_url": "https://github.com/Streamline-HQ/streamline-player/releases/download/android-v0.2.9/streamline-player-0.2.9.apk"
                }
            ]
        }
    ]"#;

    fn fixture() -> Vec<Release> {
        serde_json::from_str::<Vec<Release>>(RELEASES).unwrap()
    }

    fn target(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("update-{name}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir.join("update.apk")
    }

    fn chunks(
        items: Vec<Result<&'static [u8], String>>,
    ) -> impl FnMut() -> std::future::Ready<Result<Option<&'static [u8]>, String>> {
        let mut items = items.into_iter();
        move || std::future::ready(items.next().transpose())
    }

    #[tokio::test]
    async fn a_whole_download_lands() {
        let to = target("whole");
        let seen = std::cell::RefCell::new(vec![]);
        let done = save(chunks(vec![Ok(b"01234"), Ok(b"56789")]), &to, 10, |bytes| {
            seen.borrow_mut().push(bytes)
        })
        .await;
        assert_eq!(done, Ok(()));
        assert_eq!(fs::read(&to).unwrap(), b"0123456789");
        assert_eq!(*seen.borrow(), [5, 10]);
    }

    #[tokio::test]
    async fn a_short_download_is_deleted() {
        let to = target("short");
        let done = save(chunks(vec![Ok(b"012345")]), &to, 10, |_| {}).await;
        assert!(done.is_err());
        assert!(!to.exists());
        assert!(!to.with_extension("apk.part").exists());
    }

    #[tokio::test]
    async fn a_failed_chunk_deletes_the_file() {
        let to = target("failed");
        let done = save(
            chunks(vec![Ok(b"01234"), Err("reset".into())]),
            &to,
            10,
            |_| {},
        )
        .await;
        assert_eq!(done, Err("reset".into()));
        assert!(!to.exists());
    }

    #[tokio::test]
    async fn an_oversized_download_stops() {
        let to = target("oversized");
        let mut asked = 0;
        let done = save(
            || {
                asked += 1;
                // Finite, so a lost size guard fails the count below instead of filling the disk.
                std::future::ready(Ok((asked < 5).then_some(b"0123456789")))
            },
            &to,
            10,
            |_| {},
        )
        .await;
        assert!(done.is_err());
        assert_eq!(asked, 2);
        assert!(!to.exists());
    }

    #[test]
    fn takes_the_highest_published_android_apk() {
        let u = pick(&fixture(), "0.2.0").unwrap();
        assert_eq!((u.version.as_str(), u.size), ("0.2.10", 1000));
        assert!(u.url.ends_with("streamline-player-0.2.10.apk"));
    }

    #[test]
    fn nothing_when_running_the_newest() {
        assert_eq!(pick(&fixture(), "0.2.10"), None);
    }

    #[test]
    fn nothing_when_running_something_newer() {
        assert_eq!(pick(&fixture(), "1.0.0"), None);
    }

    #[test]
    fn compares_numbers_not_strings() {
        assert!(pick(&fixture(), "0.2.9").is_some());
    }

    #[test]
    fn an_unreadable_running_version_offers_nothing() {
        assert_eq!(pick(&fixture(), "dev"), None);
    }

    #[test]
    fn a_url_off_the_repository_is_refused() {
        let mut releases = fixture();
        releases[4].assets[0].browser_download_url =
            "https://example.com/Streamline-HQ/streamline-player/releases/download/android-v0.2.10/streamline-player-0.2.10.apk"
                .into();
        assert_eq!(pick(&releases, "0.2.0").unwrap().version, "0.2.9");
    }
}
