use serde::{Deserialize, Serialize};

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
