use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

use bytes::Bytes;
use cargohold_contracts::{EmailAdapter, EmailAttachment, EmailMessage, json};
use cargohold_services::{console_email, resend_email, smtp_email};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
};

type Received = Arc<Mutex<Vec<String>>>;

fn run(test: impl Future<Output = ()>) {
    tokio::runtime::Runtime::new().unwrap().block_on(test);
}

async fn mail_server(received: Received) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let received = received.clone();
            tokio::spawn(async move {
                let mut stream = BufReader::new(stream);
                stream.write_all(b"220 test\r\n").await.unwrap();
                let mut line = String::new();
                let mut data = None::<String>;
                while stream
                    .read_line(&mut line)
                    .await
                    .is_ok_and(|length| length > 0)
                {
                    let is_end = line == ".\r\n";
                    match &mut data {
                        Some(text) if !is_end => {
                            text.push_str(&line);
                            line.clear();
                            continue;
                        }
                        _ => {}
                    }
                    let answer = match line.split([' ', '\r']).next().unwrap() {
                        "." => {
                            received.lock().unwrap().extend(data.take());
                            "250 queued as 1\r\n"
                        }
                        "EHLO" => "250-test\r\n250 AUTH PLAIN\r\n",
                        "AUTH" => {
                            received.lock().unwrap().push(line.clone());
                            "235 welcome\r\n"
                        }
                        "DATA" => {
                            data = Some(String::new());
                            "354 go on\r\n"
                        }
                        "RCPT" => {
                            received.lock().unwrap().push(line.clone());
                            "250 ok\r\n"
                        }
                        _ => "250 ok\r\n",
                    };
                    stream.write_all(answer.as_bytes()).await.unwrap();
                    line.clear();
                }
            });
        }
    });
    port
}

fn message() -> EmailMessage {
    EmailMessage::new()
        .to(["Ada <ada@example.com>, bob@example.com"])
        .subject("Grüße")
        .text("Hello, world!")
}

#[test]
fn smtp_sends_a_message() {
    run(async {
        let received = Received::default();
        let port = mail_server(received.clone()).await;
        let email = smtp_email("test@example.com", "Test, Inc.")
            .host("127.0.0.1")
            .port(port)
            .credentials("user", "password");
        email.verify().await.unwrap();
        let sent = email
            .send(
                message()
                    .bcc(["hidden@example.com"])
                    .headers([("X-Entity".to_string(), "1\r\nX-Injected: yes".to_string())]),
            )
            .await
            .unwrap();
        assert_eq!(
            sent["accepted"],
            json!(["ada@example.com", "bob@example.com", "hidden@example.com"])
        );
        assert_eq!(sent["envelope"]["from"], "test@example.com");
        assert_eq!(sent["response"], "250 queued as 1");
        assert!(
            sent["messageId"]
                .as_str()
                .unwrap()
                .ends_with("@example.com>")
        );

        let received = received.lock().unwrap().clone();
        assert!(received.contains(&"RCPT TO:<hidden@example.com>\r\n".into()));
        assert!(received.iter().any(|line| line.starts_with("AUTH PLAIN")));
        let text = received.last().unwrap();
        for expected in [
            "From: =?utf-8?b?VGVzdCwgSW5jLg==?= <test@example.com>\r\n",
            "To: Ada <ada@example.com>, bob@example.com\r\n",
            "Subject: =?utf-8?b?R3LDvMOfZQ==?=\r\n",
            "Content-Type: text/plain; charset=utf-8\r\n",
            "\r\n\r\nHello, world!",
        ] {
            assert!(text.contains(expected), "{expected} is missing in {text}");
        }
        assert!(!text.contains("hidden"));
        assert!(!text.contains("\nX-Injected"));
    });
}

#[test]
fn smtp_sends_html_images_and_files() {
    run(async {
        let received = Received::default();
        let port = mail_server(received.clone()).await;
        let email = smtp_email("test@example.com", "Test").port(port);
        let file = |filename: &str, cid: Option<&str>| EmailAttachment {
            filename: filename.into(),
            content_type: cid.map(|_| "image/png".into()),
            cid: cid.map(Into::into),
            content: Bytes::from_static(b"content"),
        };
        let message = message()
            .html("<img src=\"cid:logo\">")
            .attachments([file("logo.png", Some("logo")), file("report.pdf", None)]);
        email.send(message).await.unwrap();
        let received = received.lock().unwrap();
        let text = received.last().unwrap();
        let mut position = 0;
        for expected in [
            "multipart/mixed",
            "multipart/alternative",
            "text/plain",
            "multipart/related",
            "text/html",
            "Content-ID: <logo>",
            "image/png",
            "attachment; filename=\"report.pdf\"",
            "application/octet-stream",
        ] {
            let found = text[position..].find(expected);
            position += found.unwrap_or_else(|| panic!("{expected} is missing in {text}"));
        }
    });
}

#[test]
fn smtp_redirects_every_recipient() {
    run(async {
        let port = mail_server(Received::default()).await;
        let email = smtp_email("test@example.com", "Test")
            .port(port)
            .override_recipient("overriden@example.com");
        let message = message().cc(["cc@example.com"]).bcc(["bcc@example.com"]);
        let sent = email.send(message).await.unwrap();
        assert_eq!(sent["accepted"], json!(["overriden@example.com"]));
    });
}

#[test]
fn smtp_tells_what_is_wrong() {
    run(async {
        let port = {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            listener.local_addr().unwrap().port()
        };
        let email = smtp_email("test@example.com", "Test").port(port);
        assert!(email.verify().await.is_err());
        let port = mail_server(Received::default()).await;
        let encrypted = smtp_email("test@example.com", "Test").port(port);
        assert!(encrypted.secure(true).verify().await.is_err());
        assert!(email.clone().skip_verify(true).verify().await.is_ok());
        let error = email.send(message().to(["nobody"])).await.unwrap_err();
        assert_eq!(error.message, "\"nobody\" is not an email address");
    });
}

async fn web_server(answer: &'static str) -> (String, Received) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/emails", listener.local_addr().unwrap());
    let received = Received::default();
    let requests = received.clone();
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let mut stream = BufReader::new(stream);
            let mut head = String::new();
            while !head.ends_with("\r\n\r\n") {
                stream.read_line(&mut head).await.unwrap();
            }
            let length = head
                .lines()
                .find_map(|line| line.strip_prefix("content-length: "));
            let mut body = vec![0; length.unwrap().parse().unwrap()];
            stream.read_exact(&mut body).await.unwrap();
            requests
                .lock()
                .unwrap()
                .extend([head, String::from_utf8(body).unwrap()]);
            stream.write_all(answer.as_bytes()).await.unwrap();
        }
    });
    (url, received)
}

#[test]
fn resend_sends_a_message() {
    run(async {
        let answer = "HTTP/1.1 200 OK\r\ncontent-length: 16\r\n\r\n{\"id\":\"abc-123\"}";
        let (url, received) = web_server(answer).await;
        let email = resend_email("secret", "test@example.com", "Test").endpoint(url);
        let headers = BTreeMap::from([("X-Entity".to_string(), "1".to_string())]);
        let attachment = EmailAttachment {
            filename: "a.txt".into(),
            content: Bytes::from_static(b"content"),
            ..EmailAttachment::default()
        };
        let message = message()
            .to(["ada@example.com"])
            .headers(headers)
            .attachments([attachment]);
        assert_eq!(
            email.send(message).await.unwrap(),
            json!({ "id": "abc-123" })
        );
        let received = received.lock().unwrap();
        assert!(received[0].starts_with("POST /emails HTTP/1.1\r\n"));
        assert!(received[0].contains("authorization: Bearer secret\r\n"));
        let body: serde_json::Value = serde_json::from_str(&received[1]).unwrap();
        assert_eq!(
            body,
            json!({
                "from": "Test <test@example.com>",
                "subject": "Grüße",
                "to": ["ada@example.com"],
                "attachments": [{ "content": "Y29udGVudA==", "filename": "a.txt" }],
                "headers": { "X-Entity": "1" },
                "html": "",
                "text": "Hello, world!",
            })
        );
    });
}

#[test]
fn resend_errors_are_told() {
    run(async {
        let cases = [
            (
                r#"{"statusCode":403,"name":"forbidden","message":"No"}"#,
                403,
                "Error sending email: forbidden - No",
            ),
            (
                "Origin is disallowed",
                422,
                "Error sending email - Origin is disallowed",
            ),
            ("", 422, "Error sending email"),
        ];
        for (body, status, message) in cases {
            let answer = format!(
                "HTTP/1.1 422 No\r\ncontent-length: {}\r\n\r\n{body}",
                body.len()
            );
            let (url, _) = web_server(answer.leak()).await;
            let email = resend_email("secret", "test@example.com", "Test").endpoint(url);
            let error = email.send(self::message()).await.unwrap_err();
            assert_eq!(error.message, message);
            assert_eq!(error.status, status);
        }
        let email =
            resend_email("secret", "test@example.com", "Test").endpoint("http://127.0.0.1:1");
        let error = email
            .send(message().attachments([EmailAttachment::default()]))
            .await
            .unwrap_err();
        assert_eq!(error.message, "Attachment is missing filename");
    });
}

#[test]
fn without_an_adapter_messages_are_only_logged() {
    run(async {
        let sent = console_email().send(message()).await.unwrap();
        assert!(sent.is_null());
    });
}
