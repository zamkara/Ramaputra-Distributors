//! Which addresses open inside the app's own window and which go to the system's browser, as in the Android and iOS apps
//! (`src/MainActivity.java`, `ios/App.swift`; README, "Links to other hosts"): the apps beside the website, which live under
//! its domain, and the addresses given as `RPD_IN_APP_URLS` (such as the HRMS single sign-on). They get none of the bridges
//! and permissions, which are the website's alone (`capabilities`, `permission`). Both are worked out from the build's
//! settings, never written here.

use tauri::Url;

/// The domain the website's apps live under: its host less the first label; none under four labels, as dropping one could
/// leave a public suffix and keep every site under it in the app.
fn family_of(host: &str) -> Option<String> {
    if host.matches('.').count() < 3 {
        return None;
    }
    host.split_once('.').map(|(_, rest)| rest.to_lowercase())
}

fn in_family(host: &str, family: Option<&str>) -> bool {
    family.is_some_and(|family| host == family || host.ends_with(&format!(".{family}")))
}

/// `https://host/path` entries, separated by commas or lines: the host, and the path or one below it (`/idp` is `/idp` and
/// `/idp/x`, not `/idpx`).
fn listed(host: &str, path: &str, list: &str) -> bool {
    list.split([',', '\n'])
        .filter_map(|item| Url::parse(item.trim()).ok())
        .any(|entry| {
            let prefix = entry.path().trim_end_matches('/');
            entry.host_str() == Some(host)
                && (prefix.is_empty() || path == prefix || path.starts_with(&format!("{prefix}/")))
        })
}

/// Whether this address opens in the app (https, the default port, and in the family or in the list).
pub fn in_app(url: &Url) -> bool {
    let Some(host) = url.host_str().map(str::to_lowercase) else {
        return false;
    };
    if url.scheme() != "https" || url.port().is_some() {
        return false;
    }
    let site = env!("RPD_UPSTREAM_URL").parse::<Url>().ok();
    let family = site
        .as_ref()
        .and_then(Url::host_str)
        .and_then(|host| family_of(&host.to_lowercase()));
    in_family(&host, family.as_deref())
        || listed(
            &host,
            url.path(),
            option_env!("RPD_IN_APP_URLS").unwrap_or(""),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn family_is_one_label_up_from_four_labels() {
        assert_eq!(family_of("a.b.c.d").as_deref(), Some("b.c.d"));
        assert_eq!(family_of("b.c.d"), None);
        assert!(in_family("hrm.b.c.d", Some("b.c.d")));
        assert!(in_family("b.c.d", Some("b.c.d")));
        assert!(!in_family("evilb.c.d", Some("b.c.d")));
        assert!(!in_family("hrm.b.c.d", None));
    }

    #[test]
    fn listed_matches_the_path_and_below() {
        let list = "https://sso.example.org/idp, https://whole.example.org";
        assert!(listed("sso.example.org", "/idp", list));
        assert!(listed("sso.example.org", "/idp/login", list));
        assert!(!listed("sso.example.org", "/idpx", list));
        assert!(!listed("sso.example.org", "/other", list));
        assert!(listed("whole.example.org", "/anything", list));
        assert!(!listed("other.example.org", "/idp", list));
        assert!(!listed("sso.example.org", "/idp", ""));
    }
}
