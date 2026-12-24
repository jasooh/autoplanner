//! Log in on Waterloo's own page, then borrow that session to fetch data.
//!
//! The app never sees the password. Cookies are held only inside the client
//! that `session_client` returns, and go away when it is dropped.

use std::{sync::Arc, time::Duration};

use anyhow::{bail, ensure, Context, Result};
use reqwest::{cookie::CookieStore, header::HeaderValue, redirect, Client};
use serde::{de::DeserializeOwned, Deserialize};
use tauri::{AppHandle, Manager, Url, WebviewUrl, WebviewWindowBuilder};

pub const LEARN: &str = "https://learn.uwaterloo.ca";

/// Opens LEARN in its own window. That window is not in any capability file,
/// so the page cannot call into the app.
pub async fn open_login(app: AppHandle) -> Result<()> {
    if let Some(window) = app.get_webview_window("login") {
        window.set_focus()?;
        return Ok(());
    }
    WebviewWindowBuilder::new(&app, "login", WebviewUrl::External(LEARN.parse()?))
        .title("Log in to LEARN")
        .inner_size(900.0, 750.0)
        .build()?;
    Ok(())
}

/// Copies the logged-in session for `base` into an HTTP client.
pub async fn session_client(app: &AppHandle, base: &Url) -> Result<Client> {
    // All windows share one cookie store, so this works after the login
    // window is closed.
    let window = app.get_webview_window("main").context("the main window is closed")?;
    let cookies: Vec<_> = window
        .cookies_for_url(base.clone())
        .context("could not read the session")?
        .iter()
        .map(|c| (c.name().to_owned(), c.value().to_owned()))
        .collect();
    ensure!(!cookies.is_empty(), "not logged in yet");
    client_with_cookies(base, &cookies)
}

/// Sends the cookies to `base` and nowhere else, even after a redirect.
fn client_with_cookies(base: &Url, cookies: &[(String, String)]) -> Result<Client> {
    let pairs: Vec<_> = cookies.iter().map(|(name, value)| format!("{name}={value}")).collect();
    let mut header = HeaderValue::from_bytes(pairs.join("; ").as_bytes())
        .ok()
        .context("the session has an unreadable cookie")?;
    header.set_sensitive(true);

    let origin = base.origin();
    Ok(Client::builder()
        .cookie_provider(Arc::new(OneSite { base: base.clone(), header }))
        .redirect(redirect::Policy::custom(move |next| {
            if next.url().origin() == origin && next.previous().len() < 10 {
                next.follow()
            } else {
                next.stop()
            }
        }))
        .referer(false)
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
        (url.origin() == self.base.origin()).then(|| self.header.clone())
    }
}

/// Asks LEARN whose session this is.
pub async fn whoami(client: &Client, base: &Url) -> Result<String> {
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Product {
        product_code: String,
        latest_version: String,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct User {
        first_name: String,
        last_name: String,
    }

    let products: Vec<Product> = get_json(client, base, "/d2l/api/versions/").await?;
    let version = &products
        .iter()
        .find(|p| p.product_code == "lp")
        .context("LEARN did not list its API version")?
        .latest_version;

    match get_json::<User>(client, base, &format!("/d2l/api/lp/{version}/users/whoami")).await {
        Ok(user) => Ok(format!("{} {}", user.first_name, user.last_name)),
        Err(e) if home_loads(client, base).await => {
            bail!("{e}. The home page does load, so the login works and only the API is blocked.")
        }
        Err(e) => bail!("{e}. The home page does not load either, so you are not logged in."),
    }
}

/// Error messages name the path and the reason, never the page or cookies.
async fn get_json<T: DeserializeOwned>(client: &Client, base: &Url, path: &str) -> Result<T> {
    let reply = client
        .get(base.join(path)?)
        .send()
        .await
        .map_err(|e| e.without_url())
        .with_context(|| format!("{path} failed"))?;
    let status = reply.status();
    ensure!(status.is_success(), "{path} answered {status}");
    reply.json().await.ok().with_context(|| format!("{path} did not return the expected data"))
}

/// A logged-out visit is redirected away from the home page.
async fn home_loads(client: &Client, base: &Url) -> bool {
    let Ok(url) = base.join("/d2l/home") else { return false };
    match client.get(url).send().await {
        Ok(r) => r.status().is_success() && r.url().path().starts_with("/d2l/home"),
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_server::{response, TestServer};

    const VERSIONS: &str = r#"[
        {"ProductCode":"le","LatestVersion":"1.80","SupportedVersions":["1.80"]},
        {"ProductCode":"lp","LatestVersion":"1.50","SupportedVersions":["1.49","1.50"]}
    ]"#;

    fn client(server: &TestServer) -> (Client, Url) {
        let base: Url = server.url.parse().unwrap();
        let cookies = [("a".into(), "SECRET1".into()), ("b".into(), "SECRET2".into())];
        (client_with_cookies(&base, &cookies).unwrap(), base)
    }

    #[tokio::test]
    async fn client_does_not_send_cookies_to_other_hosts() {
        let learn = TestServer::start(|_| response("200 OK", "", ""));
        let other = TestServer::start(|_| response("200 OK", "", ""));
        let (client, base) = client(&learn);

        client.get(base).send().await.unwrap();
        assert!(learn.next_request().contains("cookie: a=secret1; b=secret2"));

        client.get(&other.url).send().await.unwrap();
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
        let reply = client.get(base.join("/here").unwrap()).send().await.unwrap();
        assert_eq!(reply.status(), 302);
        assert_eq!(reply.url().path(), "/away");
    }

    #[tokio::test]
    async fn whoami_uses_the_current_version() {
        let learn = TestServer::start(|path| match path {
            "/d2l/api/versions/" => response("200 OK", "", VERSIONS),
            "/d2l/api/lp/1.50/users/whoami" => response(
                "200 OK",
                "",
                r#"{"Identifier":"1","FirstName":"Made","LastName":"Up","UniqueName":"mup"}"#,
            ),
            _ => response("404 Not Found", "", ""),
        });
        let (client, base) = client(&learn);
        assert_eq!(whoami(&client, &base).await.unwrap(), "Made Up");
    }

    #[tokio::test]
    async fn whoami_tells_a_blocked_api_from_a_failed_login() {
        // Whether /d2l/home loads is what separates the two.
        for (home, expected) in [
            (response("200 OK", "", "<html>Home</html>"), "only the API is blocked"),
            (response("302 Found", "Location: /d2l/login\r\n", ""), "not logged in"),
            (response("302 Found", "Location: http://127.0.0.1:1/\r\n", ""), "not logged in"),
        ] {
            let learn = TestServer::start(move |path| match path {
                "/d2l/api/versions/" => response("200 OK", "", VERSIONS),
                "/d2l/home" => home.clone(),
                "/d2l/login" => response("200 OK", "", "<html>Log in</html>"),
                _ => response("403 Forbidden", "", "SECRET page"),
            });
            let (client, base) = client(&learn);
            let e = format!("{:#}", whoami(&client, &base).await.unwrap_err());
            assert!(e.contains("403") && e.contains(expected), "{e}");
            assert!(!e.contains("SECRET"), "{e}");
        }
    }

    #[tokio::test]
    async fn a_login_page_instead_of_data_is_an_error() {
        let learn = TestServer::start(|path| match path {
            "/d2l/api/versions/" => response("200 OK", "", VERSIONS),
            "/d2l/home" => response("302 Found", "Location: /d2l/login\r\n", ""),
            _ => response("200 OK", "", "<html>Log in</html>"),
        });
        let (client, base) = client(&learn);
        let e = format!("{:#}", whoami(&client, &base).await.unwrap_err());
        assert!(e.contains("not logged in"), "{e}");
    }
}
