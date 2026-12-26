//! Sign in on the site's own page, then borrow that session to fetch data.
//!
//! The app never reads the sign-in pages, so it never sees the password.
//! Cookies are held only inside the client that `session_client` returns, and
//! go away when it is dropped.

use std::{sync::Arc, time::Duration};

use anyhow::Context;
use reqwest::{cookie::CookieStore, header::HeaderValue, redirect, Client, StatusCode};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use tauri::{webview::Cookie, AppHandle, Manager, Url};

use crate::access::Access;

pub const LEARN: &str = "https://learn.uwaterloo.ca";

/// Why a request gave no data. An empty answer is never one of these.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Problem {
    SignedOut,
    /// No answer at all.
    Offline,
    /// The site answered with an error of its own, or asked us to slow down.
    Down,
    Refused,
    Unreadable,
    /// Signed in, but the site will not answer data requests at all.
    Blocked,
}

/// The student whose session this is.
#[derive(Debug, Clone, PartialEq)]
pub struct User {
    pub id: String,
    pub name: String,
}

/// The newest API version of each part of LEARN.
pub struct Versions {
    /// Accounts and enrolments.
    pub lp: String,
    /// Course work.
    pub le: String,
}

pub(crate) const JSON: &str = "application/json";
/// Tries after the first one, for failures that may pass by themselves.
const RETRIES: u32 = 2;

/// Copies the session for `base` into an HTTP client. Works without a session
/// too: requests then answer `SignedOut`.
pub fn session_client(app: &AppHandle, base: &Url) -> anyhow::Result<Access> {
    // All windows share one cookie store, so this works after the sign-in
    // window is closed. `cookies_for_url` is not used because on a Mac it
    // leaves out cookies set for a parent domain.
    let window = app.get_webview_window("main").context("the main window is closed")?;
    let all = window.cookies().context("could not read the session")?;
    let total = all.len();
    let cookies = cookies_for(all, base);
    log(|| {
        let names: Vec<_> = cookies.iter().map(|(name, _)| name.as_str()).collect();
        format!(
            "{} of {total} cookies are for {base}: {}",
            names.len(),
            names.join(", ")
        )
    });
    Ok(Access::Direct(client_with_cookies(base, &cookies)?))
}

/// The cookies a browser would send to `base`.
fn cookies_for(all: Vec<Cookie<'static>>, base: &Url) -> Vec<(String, String)> {
    let host = base.host_str().unwrap_or_default();
    all.iter()
        .filter(|c| {
            c.domain().is_some_and(|d| {
                let d = d.trim_start_matches('.');
                host == d || host.strip_suffix(d).is_some_and(|rest| rest.ends_with('.'))
            })
        })
        .filter(|c| c.path().is_none_or(|p| p == "/"))
        .filter(|c| c.secure() != Some(true) || base.scheme() == "https")
        .map(|c| (c.name().to_owned(), c.value().to_owned()))
        .collect()
}

/// Sends the cookies to `base` and nowhere else, even after a redirect.
pub(crate) fn client_with_cookies(base: &Url, cookies: &[(String, String)]) -> anyhow::Result<Client> {
    let pairs: Vec<_> = cookies.iter().map(|(name, value)| format!("{name}={value}")).collect();
    let mut header = HeaderValue::from_bytes(pairs.join("; ").as_bytes())
        .ok()
        .context("the session has an unreadable cookie")?;
    header.set_sensitive(true);

    let origin = base.origin();
    Ok(Client::builder()
        .cookie_provider(Arc::new(OneSite {
            base: base.clone(),
            header,
        }))
        .redirect(redirect::Policy::custom(move |next| {
            if next.url().origin() == origin && next.previous().len() < 10 {
                next.follow()
            } else {
                next.stop()
            }
        }))
        .referer(false)
        .user_agent(concat!("Autoplanner/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(30))
        .build()?)
}

struct OneSite {
    base: Url,
    header: HeaderValue,
}

impl CookieStore for OneSite {
    /// Ignores new cookies: this is a read-only copy of the session.
    fn set_cookies(&self, _: &mut dyn Iterator<Item = &HeaderValue>, _: &Url) {}

    fn cookies(&self, url: &Url) -> Option<HeaderValue> {
        (url.origin() == self.base.origin() && !self.header.is_empty()).then(|| self.header.clone())
    }
}

pub async fn versions(client: &Access, base: &Url) -> Result<Versions, Problem> {
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Product {
        product_code: String,
        latest_version: String,
    }
    let products: Vec<Product> = get_json(client, join(base, "/d2l/api/versions/")?, JSON).await?;
    let latest = |code: &str| {
        products
            .iter()
            .find(|p| p.product_code == code)
            .map(|p| p.latest_version.clone())
            .ok_or(Problem::Unreadable)
    };
    Ok(Versions {
        lp: latest("lp")?,
        le: latest("le")?,
    })
}

/// Asks LEARN whose session this is. This is the only proof of a login: LEARN
/// sets its cookies even when it refuses one.
pub async fn whoami(client: &Access, base: &Url) -> Result<User, Problem> {
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Reply {
        identifier: String,
        first_name: String,
    }
    let ask = async {
        let v = versions(client, base).await?;
        let url = join(base, &format!("/d2l/api/lp/{}/users/whoami", v.lp))?;
        get_json::<Reply>(client, url, JSON).await
    };
    match ask.await {
        Ok(r) => Ok(User {
            id: r.identifier,
            name: r.first_name,
        }),
        Err(p @ (Problem::Offline | Problem::Down)) => Err(p),
        // A signed-out answer has many forms. The sign-in window finds out
        // whether something else is wrong.
        Err(_) => Err(Problem::SignedOut),
    }
}

/// Prints to the terminal while developing. Never pass it cookies, page
/// contents or anything after a "?", which can hold sign-in codes.
pub(crate) fn log(line: impl FnOnce() -> String) {
    if cfg!(all(debug_assertions, not(test))) {
        eprintln!("[check] {}", line());
    }
}

/// What is wrong with an answer, without quoting it.
fn describe(e: &serde_json::Error) -> String {
    let text = e.to_string();
    match text.split(" at line").next() {
        Some(missing) if missing.starts_with("missing field") => missing.to_owned(),
        _ => format!("{:?} problem at line {} column {}", e.classify(), e.line(), e.column()),
    }
}

pub async fn get_json<T: DeserializeOwned>(client: &Access, url: Url, accept: &str) -> Result<T, Problem> {
    let body = get(client, url, accept).await?;
    serde_json::from_str(&body).map_err(|e| {
        log(|| format!("  not the expected JSON: {}", describe(&e)));
        // Real data that mentions the login page still parses, so it never
        // gets here.
        if body.trim_start().starts_with('<') && body.contains("/d2l/login") {
            Problem::SignedOut
        } else {
            Problem::Unreadable
        }
    })
}

pub async fn get_page(client: &Access, url: Url) -> Result<String, Problem> {
    get(client, url, "text/html").await
}

/// The body of a page that is not a sign-in page or a refusal.
async fn get(client: &Access, url: Url, accept: &str) -> Result<String, Problem> {
    let (status, url, body) = fetch(client, url, accept).await?;
    let sign_in = ["/d2l/login", "/oidc/"].iter().any(|p| url.path().starts_with(p));
    if status.is_redirection() || status == StatusCode::UNAUTHORIZED || sign_in {
        return Err(Problem::SignedOut);
    }
    if !status.is_success() {
        return Err(Problem::Refused);
    }
    // The outline site may answer with a page that only leads to the sign-in.
    if body.trim_start().starts_with('<') && body.contains("data-redirect-url=\"/oidc/") {
        return Err(Problem::SignedOut);
    }
    Ok(body)
}

/// Sends a GET, trying again if the failure may be brief. Returns the final
/// address too, because LEARN shows some errors by redirecting.
async fn fetch(access: &Access, url: Url, accept: &str) -> Result<(StatusCode, Url, String), Problem> {
    let mut tries = 0;
    loop {
        let mut wait = pause(tries);
        let problem = match access.get(&url, accept).await {
            Ok(r) if r.status == StatusCode::TOO_MANY_REQUESTS => {
                match r.retry_after {
                    // Too long to keep someone waiting.
                    Some(seconds) if seconds > 60 => return Err(Problem::Down),
                    Some(seconds) => wait = Duration::from_secs(seconds),
                    None => {}
                }
                Problem::Down
            }
            Ok(r) if r.status.is_server_error() => Problem::Down,
            Ok(r) => return Ok((r.status, r.url, r.body)),
            // The page has moved on. Trying again can't help.
            Err(Problem::SignedOut) => return Err(Problem::SignedOut),
            Err(p) => p,
        };
        if tries == RETRIES {
            return Err(problem);
        }
        tries += 1;
        tokio::time::sleep(wait).await;
    }
}

fn pause(tries: u32) -> Duration {
    if cfg!(test) {
        Duration::from_millis(1)
    } else {
        Duration::from_secs(1 + 2 * u64::from(tries))
    }
}

/// Joins a path to `base`, refusing to leave that site.
pub(crate) fn join(base: &Url, path: &str) -> Result<Url, Problem> {
    let url = base.join(path).map_err(|_| Problem::Unreadable)?;
    if url.origin() == base.origin() {
        Ok(url)
    } else {
        Err(Problem::Unreadable)
    }
}

#[cfg(test)]
pub(crate) mod testing {
    use super::*;
    use crate::test_server::TestServer;

    pub const VERSIONS: &str = r#"[
        {"ProductCode":"le","LatestVersion":"1.80","SupportedVersions":["1.80"]},
        {"ProductCode":"lp","LatestVersion":"1.50","SupportedVersions":["1.49","1.50"]}
    ]"#;
    pub const USER: &str = r#"{"Identifier":"7","FirstName":"Made","LastName":"Up","UniqueName":"mup"}"#;
    /// What an expired session gets, with status 200.
    pub const EXPIRED: &str = "<html><script>window.location='/d2l/login?sessionExpired=1'</script></html>";

    pub fn client(server: &TestServer) -> (Access, Url) {
        let base: Url = server.url.parse().unwrap();
        let cookies = [("a".into(), "SECRET1".into()), ("b".into(), "SECRET2".into())];
        (Access::Direct(client_with_cookies(&base, &cookies).unwrap()), base)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::testing::*;
    use super::*;
    use crate::test_server::{response, TestServer};

    fn http(access: &Access) -> &Client {
        let Access::Direct(client) = access else {
            panic!("tests have no window")
        };
        client
    }

    async fn get_from(server: &TestServer) -> Result<Vec<u8>, Problem> {
        let (client, base) = client(server);
        get_json(&client, base.join("/data").unwrap(), JSON).await
    }

    #[tokio::test]
    async fn client_does_not_send_cookies_to_other_hosts() {
        let learn = TestServer::start(|_| response("200 OK", "", ""));
        let other = TestServer::start(|_| response("200 OK", "", ""));
        let (client, base) = client(&learn);

        http(&client).get(base).send().await.unwrap();
        assert!(learn.next_request().contains("cookie: a=secret1; b=secret2"));

        http(&client).get(&other.url).send().await.unwrap();
        assert!(!other.next_request().contains("cookie"));
    }

    #[tokio::test]
    async fn redirects_to_other_hosts_are_not_followed() {
        let other = TestServer::start(|_| response("200 OK", "", ""));
        let to = format!("Location: {}/login\r\n", other.url);
        let learn = TestServer::start(move |path| match path {
            "/here" => response("302 Found", "Location: /away\r\n", ""),
            _ => response("302 Found", &to, ""),
        });
        let (client, base) = client(&learn);
        let reply = http(&client).get(base.join("/here").unwrap()).send().await.unwrap();
        assert_eq!(reply.status(), 302);
        assert_eq!(reply.url().path(), "/away");
    }

    #[test]
    fn only_cookies_a_browser_would_send_are_used() {
        let cookie = |text: &str| Cookie::parse(text.to_owned()).unwrap();
        let all = vec![
            cookie("own=1; Domain=learn.uwaterloo.ca; Path=/"),
            cookie("campus=2; Domain=.uwaterloo.ca; Path=/"),
            cookie("other=3; Domain=adfs.uwaterloo.ca; Path=/"),
            cookie("lookalike=4; Domain=notlearn.uwaterloo.ca; Path=/"),
            cookie("suffix=5; Domain=loo.ca; Path=/"),
            cookie("folder=6; Domain=learn.uwaterloo.ca; Path=/shibboleth"),
            cookie("nowhere=7"),
        ];
        let names: Vec<_> = cookies_for(all, &LEARN.parse().unwrap())
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        assert_eq!(names, ["own", "campus"]);

        let secure = vec![cookie("s=1; Domain=learn.uwaterloo.ca; Path=/; Secure")];
        assert_eq!(cookies_for(secure, &"http://learn.uwaterloo.ca".parse().unwrap()), []);
    }

    #[tokio::test]
    async fn whoami_uses_the_current_version() {
        let learn = TestServer::start(|path| match path {
            "/d2l/api/versions/" => response("200 OK", "", VERSIONS),
            "/d2l/api/lp/1.50/users/whoami" => response("200 OK", "", USER),
            _ => response("404 Not Found", "", ""),
        });
        let (client, base) = client(&learn);
        let user = whoami(&client, &base).await.unwrap();
        assert_eq!(
            user,
            User {
                id: "7".into(),
                name: "Made".into()
            }
        );
    }

    #[tokio::test]
    async fn no_name_means_signed_out_whatever_the_home_page_says() {
        // LEARN can answer a signed-out visit to its home page with status 200,
        // so only the sign-in window can tell a blocked API from no session.
        let sign_in = "<html>Choose how to sign in</html>";
        for reply in [
            response("403 Forbidden", "", ""),
            response("404 Not Found", "", ""),
            response("200 OK", "", sign_in),
        ] {
            let learn = TestServer::start(move |path| match path {
                "/d2l/api/versions/" => response("200 OK", "", VERSIONS),
                "/d2l/home" => response("200 OK", "", sign_in),
                _ => reply.clone(),
            });
            let (client, base) = client(&learn);
            assert_eq!(whoami(&client, &base).await, Err(Problem::SignedOut));
        }
    }

    #[test]
    fn the_log_names_a_fault_without_the_data() {
        #[derive(Debug, Deserialize)]
        #[allow(dead_code)]
        struct Reply {
            id: u8,
        }
        let fault = |json| describe(&serde_json::from_str::<Reply>(json).unwrap_err());
        assert_eq!(fault("{}"), "missing field `id`");
        assert!(!fault(r#"{"id":"SECRET"}"#).contains("SECRET"));
    }

    #[tokio::test]
    async fn every_bad_answer_has_the_right_reason() {
        for (reply, expected) in [
            (response("200 OK", "", EXPIRED), Problem::SignedOut),
            (response("401 Unauthorized", "", ""), Problem::SignedOut),
            (
                response("302 Found", "Location: http://127.0.0.1:1/\r\n", ""),
                Problem::SignedOut,
            ),
            (response("403 Forbidden", "", ""), Problem::Refused),
            (response("404 Not Found", "", ""), Problem::Refused),
            (response("503 Service Unavailable", "", ""), Problem::Down),
            (
                response("429 Too Many Requests", "Retry-After: 0\r\n", ""),
                Problem::Down,
            ),
            (
                response("200 OK", "", "<html>Something else</html>"),
                Problem::Unreadable,
            ),
            (response("200 OK", "", "{\"not\":\"a list\"}"), Problem::Unreadable),
            (response("200 OK", "", ""), Problem::Unreadable),
        ] {
            let text = reply.clone();
            let server = TestServer::start(move |_| reply.clone());
            assert_eq!(get_from(&server).await, Err(expected), "{text}");
        }
        let nobody = "http://127.0.0.1:1".parse::<Url>().unwrap();
        let client = Access::Direct(client_with_cookies(&nobody, &[]).unwrap());
        assert_eq!(get_json::<()>(&client, nobody, JSON).await, Err(Problem::Offline));
    }

    #[tokio::test]
    async fn a_brief_failure_is_retried() {
        for first in ["503 Service Unavailable", "429 Too Many Requests"] {
            let calls = AtomicUsize::new(0);
            let server = TestServer::start(move |_| match calls.fetch_add(1, Ordering::SeqCst) {
                0 => response(first, "Retry-After: 0\r\n", ""),
                _ => response("200 OK", "", "[1]"),
            });
            assert_eq!(get_from(&server).await, Ok(vec![1]), "{first}");
        }
    }
}
