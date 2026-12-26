use std::sync::{Arc, Mutex};

use cargohold::Value;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};

pub struct Fake {
    requests: Arc<Mutex<Vec<String>>>,
    pub url: String,
}

impl Fake {
    pub async fn start(
        versions: &'static [&str],
        mut answer: impl FnMut(&str) -> Value + Send + 'static,
    ) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::<Mutex<Vec<_>>>::default();
        let own = requests.clone();
        tokio::spawn(async move {
            loop {
                let (mut stream, _) = listener.accept().await.unwrap();
                let request = read(&mut stream).await;
                let (head, body) = request.split_once("\r\n\r\n").unwrap();
                assert!(head.contains("authorization: Bearer sk_test_1"));
                let has = |version: &&str| head.contains(&format!("stripe-version: {version}"));
                assert!(versions.iter().any(has));
                let line = str::replace(head.lines().next().unwrap(), " HTTP/1.1", "");
                let line = format!("{line} {body}").trim().to_owned();
                let answer = answer(&line).to_string();
                own.lock().unwrap().push(line);
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n",
                    answer.len()
                );
                stream.write_all((head + &answer).as_bytes()).await.unwrap();
            }
        });
        Self { requests, url }
    }

    pub fn requests(&self) -> Vec<String> {
        std::mem::take(&mut self.requests.lock().unwrap())
    }
}

async fn read(stream: &mut TcpStream) -> String {
    let mut request = Vec::new();
    loop {
        stream.read_buf(&mut request).await.unwrap();
        let text = String::from_utf8_lossy(&request);
        let Some((head, body)) = text.split_once("\r\n\r\n") else {
            continue;
        };
        let length = head
            .lines()
            .find_map(|line| line.strip_prefix("content-length: "))
            .map_or(0, |length| length.parse().unwrap());
        if body.len() >= length {
            return text.into_owned();
        }
    }
}
