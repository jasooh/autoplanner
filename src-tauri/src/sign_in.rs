//! The sign-in window. The student does everything in it; the app only notices
//! when they are done.

use std::time::{Duration, Instant};

use anyhow::Context;
use tauri::{webview::NewWindowResponse, AppHandle, Manager, Url, WebviewUrl, WebviewWindowBuilder};

use crate::crowdmark::{crowdmark_deadlines, CROWDMARK, SIGN_IN};
use crate::session::{session_client, whoami, Problem, LEARN};

const WINDOW: &str = "login";

#[derive(Clone, Copy)]
pub enum Site {
    Learn,
    Crowdmark,
}

impl Site {
    pub fn base(self) -> Url {
        match self {
            Site::Learn => LEARN,
            Site::Crowdmark => CROWDMARK,
        }
        .parse()
        .expect("a valid address")
    }

    fn start(self) -> Url {
        match self {
            Site::Learn => self.base(),
            Site::Crowdmark => SIGN_IN.parse().expect("a valid address"),
        }
    }

    /// Whether this page is worth asking about. It proves nothing by itself.
    fn arrived(self, url: &Url) -> bool {
        url.origin() == self.base().origin()
            && url.path().starts_with(match self {
                Site::Learn => "/d2l/home",
                Site::Crowdmark => "/student",
            })
    }

    async fn test(self, app: &AppHandle) -> anyhow::Result<Result<(), Problem>> {
        let base = self.base();
        let client = session_client(app, &base)?;
        Ok(match self {
            Site::Learn => whoami(&client, &base).await.map(drop),
            Site::Crowdmark => crowdmark_deadlines(&client, &base).await.map(drop),
        })
    }
}

/// Returns once the student is signed in. `Ok(false)` means they closed the
/// window. Opens no window if the last session still works.
pub async fn sign_in(app: &AppHandle, site: Site) -> anyhow::Result<Result<bool, Problem>> {
    match site.test(app).await? {
        Ok(()) => return Ok(Ok(true)),
        Err(Problem::SignedOut) => {}
        Err(p) => return Ok(Err(p)),
    }
    open(app, site)?;

    let mut last: Option<(Url, Instant)> = None;
    loop {
        tokio::time::sleep(Duration::from_millis(700)).await;
        let Some(window) = app.get_webview_window(WINDOW) else { return Ok(Ok(false)) };
        let Ok(url) = window.url() else { continue };
        // The window has no address bar, so say where the password would go.
        let _ = window.set_title(&format!("Sign in: {}", url.host_str().unwrap_or("loading")));
        let just_asked = last
            .as_ref()
            .is_some_and(|(asked, at)| *asked == url && at.elapsed() < Duration::from_secs(5));
        if !site.arrived(&url) || just_asked {
            continue;
        }
        let result = site.test(app).await?;
        last = Some((url, Instant::now()));
        match result {
            Err(Problem::SignedOut | Problem::Offline | Problem::Down) => {}
            other => {
                window.destroy()?;
                return Ok(other.map(|()| true));
            }
        }
    }
}

/// This window is not in any capability file, so its pages cannot call into
/// the app.
fn open(app: &AppHandle, site: Site) -> anyhow::Result<()> {
    close(app)?;
    let handle = app.clone();
    WebviewWindowBuilder::new(app, WINDOW, WebviewUrl::External(site.start()))
        .title("Sign in")
        .inner_size(900.0, 750.0)
        .on_new_window(move |url, _| {
            // Open it here instead, where the app can tell when it is done.
            let handle = handle.clone();
            tauri::async_runtime::spawn(async move {
                if let Some(window) = handle.get_webview_window(WINDOW) {
                    let _ = window.navigate(url);
                }
            });
            NewWindowResponse::Deny
        })
        .build()?;
    Ok(())
}

pub fn show(app: &AppHandle) -> anyhow::Result<()> {
    let window = app.get_webview_window(WINDOW).context("the sign-in window is closed")?;
    window.unminimize()?;
    window.set_focus()?;
    Ok(())
}

/// Also ends a waiting `sign_in`.
pub fn close(app: &AppHandle) -> anyhow::Result<()> {
    if let Some(window) = app.get_webview_window(WINDOW) {
        window.destroy()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_sites_own_inside_pages_are_tested() {
        for (site, url, expected) in [
            (Site::Learn, "https://learn.uwaterloo.ca/d2l/home", true),
            (Site::Learn, "https://learn.uwaterloo.ca/d2l/home/6606", true),
            (Site::Learn, "https://learn.uwaterloo.ca/d2l/login?sessionExpired=1", false),
            (Site::Learn, "https://adfs.uwaterloo.ca/d2l/home", false),
            (Site::Learn, "http://learn.uwaterloo.ca/d2l/home", false),
            (Site::Crowdmark, "https://app.crowdmark.com/student/courses", true),
            (Site::Crowdmark, "https://app.crowdmark.com/sign-in/waterloo", false),
            (Site::Crowdmark, "https://learn.uwaterloo.ca/student", false),
        ] {
            assert_eq!(site.arrived(&url.parse().unwrap()), expected, "{url}");
        }
    }
}
