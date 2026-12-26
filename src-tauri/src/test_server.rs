//! A tiny local web server, so tests never touch the network.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::mpsc::{channel, Receiver};

pub struct TestServer {
    pub url: String,
    requests: Receiver<String>,
}

impl TestServer {
    /// `reply` gets the request path and returns a raw HTTP response.
    pub fn start(reply: impl Fn(&str) -> String + Send + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let (tx, requests) = channel();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let head: Vec<String> = BufReader::new(&stream)
                    .lines()
                    .map_while(Result::ok)
                    .take_while(|line| !line.is_empty())
                    .collect();
                let path = head.first().and_then(|l| l.split(' ').nth(1)).unwrap_or("").to_owned();
                let _ = stream.write_all(reply(&path).as_bytes());
                let _ = tx.send(head.join("\n").to_lowercase());
            }
        });
        Self { url, requests }
    }

    /// The headers of the next request, lowercased.
    pub fn next_request(&self) -> String {
        self.requests
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("no request arrived")
    }
}

pub fn response(status: &str, headers: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}
