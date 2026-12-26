//! The sign-in window. The student does everything in it; the app only notices
//! when they are done.

use std::time::{Duration, Instant};

use anyhow::Context;
use tauri::{webview::NewWindowResponse, AppHandle, Manager, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::access::Access;
use crate::crowdmark::{self, CROWDMARK, SIGN_IN};
use crate::odyssey::{self, ODYSSEY, SCHEDULE};
use crate::outline_site::{self, OUTLINE};
use crate::session::{log, session_client, whoami, Problem, LEARN};

#[derive(Debug, Clone, Copy)]
pub enum Site {
    Learn,
    Outline,
    Crowdmark,
    Odyssey,
}

impl Site {
    const ALL: [Site; 4] = [Site::Learn, Site::Outline, Site::Crowdmark, Site::Odyssey];

    /// None of these windows is in a capability file, so their pages cannot call into
    /// the app.
    fn window(self) -> &'static str {
        match self {
            Site::Learn => "login",
            Site::Outline => "login-outline",
            Site::Crowdmark => "login-crowdmark",
            Site::Odyssey => "login-odyssey",
        }
    }

    pub fn base(self) -> Url {
        match self {
            Site::Learn => LEARN,
            Site::Outline => OUTLINE,
            Site::Crowdmark => CROWDMARK,
            Site::Odyssey => ODYSSEY,
        }
        .parse()
        .expect("a valid address")
    }

    fn start(self) -> Url {
        match self {
            Site::Learn => self.base(),
            // Straight to the sign-in, because the front page may open without it.
            Site::Outline => self.base().join("/oidc/login/?next=/viewer/").expect("a valid address"),
            Site::Crowdmark => SIGN_IN.parse().expect("a valid address"),
            Site::Odyssey => self.base().join(SCHEDULE).expect("a valid address"),
        }
    }

    /// Whether this page is worth asking about. It proves nothing by itself.
    fn arrived(self, url: &Url) -> bool {
        url.origin() == self.base().origin()
            && url.path().starts_with(match self {
                Site::Learn => "/d2l/home",
                Site::Outline => "/viewer",
                Site::Crowdmark => "/student",
                Site::Odyssey => SCHEDULE,
            })
    }

    async fn test(self, access: &Access) -> Result<(), Problem> {
        let base = self.base();
        match self {
            Site::Learn => whoami(access, &base).await.map(drop),
            Site::Outline => outline_site::signed_in(access, &base).await,
            Site::Crowdmark => crowdmark::read(access, &base).await.map(drop),
            Site::Odyssey => odyssey::read(access, &base).await.map(drop),
        }
    }
}

/// The way that works for `site`. `sign_in` leaves its window open, hidden,
/// only if borrowing the session was not enough.
pub fn access(app: &AppHandle, site: Site) -> anyhow::Result<Access> {
    match app.get_webview_window(site.window()) {
        Some(window) if window.url().is_ok_and(|u| site.arrived(&u)) => Ok(Access::Window(Box::new(window))),
        _ => session_client(app, &site.base()),
    }
}

/// Returns once the student is signed in. `Ok(false)` means they closed the
/// window. Opens no window if the last session still works.
pub async fn sign_in(app: &AppHandle, site: Site) -> anyhow::Result<Result<bool, Problem>> {
    match site.test(&access(app, site)?).await {
        Ok(()) => return Ok(Ok(true)),
        Err(p @ (Problem::Offline | Problem::Down)) => return Ok(Err(p)),
        Err(_) => {}
    }
    open(app, site)?;

    let mut last: Option<(Url, Instant)> = None;
    let mut stay = Stay::default();
    loop {
        tokio::time::sleep(Duration::from_millis(700)).await;
        let Some(window) = app.get_webview_window(site.window()) else {
            return Ok(Ok(false));
        };
        let Ok(url) = window.url() else { continue };
        // The window has no address bar, so say where the password would go.
        let _ = window.set_title(&format!("Sign in: {}", url.host_str().unwrap_or("loading")));
        let just_asked = last
            .as_ref()
            .is_some_and(|(asked, at)| *asked == url && at.elapsed() < Duration::from_secs(5));
        if !site.arrived(&url) {
            stay.left();
            continue;
        }
        if just_asked {
            continue;
        }
        let mut result = site.test(&session_client(app, &site.base())?).await;
        if result.is_err() {
            // The page itself has the whole session, not a copy of it.
            result = site.test(&Access::Window(Box::new(window.clone()))).await;
            if result.is_ok() {
                log(|| format!("{site:?}: only works through its window"));
                window.hide()?;
                return Ok(Ok(true));
            }
        }
        last = Some((url.clone(), Instant::now()));
        let done = match result {
            Ok(()) => Ok(true),
            Err(Problem::Offline | Problem::Down) => continue,
            Err(_) if !stay.refused_at(&url) => continue,
            // The window shows an inside page, so the student is signed in.
            Err(_) => Err(Problem::Blocked),
        };
        window.destroy()?;
        return Ok(done);
    }
}

/// Checks to make on one page before deciding that the site refuses this app.
const TRIES: u32 = 4;

/// How long the window has stayed on one page that should have worked.
#[derive(Default)]
struct Stay {
    page: Option<Url>,
    refusals: u32,
}

impl Stay {
    /// Counts a refusal. `true` once it can no longer be a slow sign-in.
    fn refused_at(&mut self, page: &Url) -> bool {
        if self.page.as_ref() != Some(page) {
            *self = Stay {
                page: Some(page.clone()),
                refusals: 0,
            };
        }
        self.refusals += 1;
        self.refusals >= TRIES
    }

    fn left(&mut self) {
        *self = Stay::default();
    }
}

fn open(app: &AppHandle, site: Site) -> anyhow::Result<()> {
    if let Some(old) = app.get_webview_window(site.window()) {
        old.destroy()?;
    }
    let handle = app.clone();
    WebviewWindowBuilder::new(app, site.window(), WebviewUrl::External(site.start()))
        .title("Sign in")
        .inner_size(900.0, 750.0)
        .min_inner_size(480.0, 560.0)
        .on_new_window(move |url, _| {
            // Open it here instead, where the app can tell when it is done.
            let handle = handle.clone();
            tauri::async_runtime::spawn(async move {
                if let Some(window) = handle.get_webview_window(site.window()) {
                    let _ = window.navigate(url);
                }
            });
            NewWindowResponse::Deny
        })
        .build()?;
    Ok(())
}

fn windows(app: &AppHandle) -> impl Iterator<Item = WebviewWindow> + '_ {
    Site::ALL
        .into_iter()
        .filter_map(|site| app.get_webview_window(site.window()))
}

/// The window the student is using, not one kept hidden for its session.
fn visible(app: &AppHandle) -> Option<WebviewWindow> {
    windows(app).find(|w| w.is_visible().unwrap_or(true))
}

pub fn show(app: &AppHandle) -> anyhow::Result<()> {
    let window = visible(app).context("the sign-in window is closed")?;
    window.unminimize()?;
    window.set_focus()?;
    Ok(())
}

/// Ends a waiting `sign_in`.
pub fn cancel(app: &AppHandle) -> anyhow::Result<()> {
    if let Some(window) = visible(app) {
        window.destroy()?;
    }
    Ok(())
}

pub fn close_all(app: &AppHandle) -> anyhow::Result<()> {
    for window in windows(app) {
        window.destroy()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gives_up_only_after_staying_on_the_home_page() {
        let mut stay = Stay::default();
        let home: Url = "https://learn.uwaterloo.ca/d2l/home".parse().unwrap();
        for _ in 0..TRIES - 1 {
            assert!(!stay.refused_at(&home));
        }
        // Moving on, for example to sign in, starts the count again.
        stay.left();
        for _ in 0..TRIES - 1 {
            assert!(!stay.refused_at(&home));
        }
        assert!(stay.refused_at(&home));
    }

    #[test]
    fn only_the_sites_own_inside_pages_are_tested() {
        for (site, url, expected) in [
            (Site::Learn, "https://learn.uwaterloo.ca/d2l/home", true),
            (Site::Learn, "https://learn.uwaterloo.ca/d2l/home/6606", true),
            (
                Site::Learn,
                "https://learn.uwaterloo.ca/d2l/login?sessionExpired=1",
                false,
            ),
            (Site::Learn, "https://adfs.uwaterloo.ca/d2l/home", false),
            (Site::Learn, "http://learn.uwaterloo.ca/d2l/home", false),
            (Site::Outline, "https://outline.uwaterloo.ca/viewer/", true),
            (
                Site::Outline,
                "https://outline.uwaterloo.ca/oidc/login/?next=/viewer/",
                false,
            ),
            (Site::Crowdmark, "https://app.crowdmark.com/student/courses", true),
            (Site::Crowdmark, "https://app.crowdmark.com/sign-in/waterloo", false),
            (Site::Crowdmark, "https://learn.uwaterloo.ca/student", false),
            (Site::Odyssey, "https://odyssey.uwaterloo.ca/teaching/schedule", true),
            (
                Site::Odyssey,
                "https://odyssey.uwaterloo.ca/mellon/login?ReturnTo=x",
                false,
            ),
        ] {
            assert_eq!(site.arrived(&url.parse().unwrap()), expected, "{url}");
        }
    }
}
