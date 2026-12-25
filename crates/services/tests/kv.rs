use std::{
    collections::BTreeMap,
    env,
    sync::{Arc, Mutex},
};

use cargohold_contracts::{
    Config, Database, DatabaseAdapter, KvAdapter, KvStore, Memory, SanitizedCollection,
    SanitizedConfig, json,
};
use cargohold_services::{DatabaseKv, database_kv, redis_kv};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
};

fn run(test: impl Future<Output = ()>) {
    tokio::runtime::Runtime::new().unwrap().block_on(test);
}

async fn database(kv: &DatabaseKv) -> Arc<dyn Database> {
    let config = Config::new("secret", Memory);
    let config = SanitizedConfig {
        settings: config.settings,
        collections: vec![Arc::new(SanitizedCollection::from(
            kv.collection().unwrap(),
        ))],
        globals: Vec::new(),
        blocks: Vec::new(),
    };
    DatabaseAdapter::connect(&Memory, Arc::new(config))
        .await
        .unwrap()
}

async fn check(kv: &dyn KvStore) {
    kv.set("my-key-1", json!({ "userID": 1 })).await.unwrap();
    kv.set("my-key-2", json!({ "userID": 2 })).await.unwrap();
    assert_eq!(
        kv.get("my-key-1").await.unwrap(),
        Some(json!({ "userID": 1 }))
    );
    assert_eq!(kv.get("my-key-3").await.unwrap(), None);
    assert!(kv.has("my-key-2").await.unwrap());
    assert!(!kv.has("my-key-3").await.unwrap());
    let mut keys = kv.keys().await.unwrap();
    keys.sort();
    assert_eq!(keys, ["my-key-1", "my-key-2"]);

    kv.set("my-key-1", json!("öäü\r\n")).await.unwrap();
    assert_eq!(kv.get("my-key-1").await.unwrap(), Some(json!("öäü\r\n")));
    kv.delete("my-key-1").await.unwrap();
    assert_eq!(kv.get("my-key-1").await.unwrap(), None);
    assert!(!kv.has("my-key-1").await.unwrap());
    assert_eq!(kv.keys().await.unwrap(), ["my-key-2"]);

    kv.clear().await.unwrap();
    assert_eq!(kv.get("my-key-2").await.unwrap(), None);
    assert!(kv.keys().await.unwrap().is_empty());
}

#[test]
fn values_are_kept_in_memory() {
    run(async {
        let db = database(&database_kv()).await;
        check(&*KvAdapter::connect(&Memory, db).await.unwrap()).await;
    });
}

#[test]
fn values_are_kept_in_the_database() {
    run(async {
        let kv = database_kv();
        let db = database(&kv).await;
        check(&*kv.connect(db).await.unwrap()).await;
    });
}

#[test]
fn the_collection_can_be_changed() {
    run(async {
        let kv = database_kv().collection_overrides(|mut collection| {
            collection.slug = "values".into();
            collection
        });
        assert_eq!(kv.collection().unwrap().slug, "values");
        let db = database(&kv).await;
        check(&*kv.connect(db).await.unwrap()).await;
    });
}

type Stored = Arc<Mutex<BTreeMap<String, Vec<u8>>>>;

async fn read_command(stream: &mut BufReader<TcpStream>) -> Option<Vec<Vec<u8>>> {
    let mut line = String::new();
    stream.read_line(&mut line).await.ok()?;
    let count = line.trim().strip_prefix('*')?.parse().ok()?;
    let mut parts = Vec::new();
    for _ in 0..count {
        line.clear();
        stream.read_line(&mut line).await.ok()?;
        let length: usize = line.trim().strip_prefix('$')?.parse().ok()?;
        let mut part = vec![0; length + 2];
        stream.read_exact(&mut part).await.ok()?;
        part.truncate(length);
        parts.push(part);
    }
    Some(parts)
}

fn bulk(text: &[u8]) -> Vec<u8> {
    let mut answer = format!("${}\r\n", text.len()).into_bytes();
    answer.extend(text);
    answer.extend(b"\r\n");
    answer
}

fn answer(stored: &Stored, is_open: &mut bool, parts: &[Vec<u8>]) -> Vec<u8> {
    let mut stored = stored.lock().unwrap();
    let texts: Vec<_> = parts
        .iter()
        .map(|part| String::from_utf8_lossy(part).into_owned())
        .collect();
    let texts: Vec<_> = texts.iter().map(String::as_str).collect();
    match texts[..] {
        ["AUTH", "user", "p@ss"] => {
            *is_open = true;
            b"+OK\r\n".to_vec()
        }
        _ if !*is_open => b"-NOAUTH Authentication required.\r\n".to_vec(),
        ["SELECT", "2"] => b"+OK\r\n".to_vec(),
        ["SET", key, _] => {
            stored.insert(key.into(), parts[2].clone());
            b"+OK\r\n".to_vec()
        }
        ["GET", key] => stored
            .get(key)
            .map_or(b"$-1\r\n".to_vec(), |value| bulk(value)),
        ["EXISTS", key] => format!(":{}\r\n", i32::from(stored.contains_key(key))).into(),
        ["DEL", ..] => {
            let removed = texts[1..]
                .iter()
                .filter(|key| stored.remove(**key).is_some());
            format!(":{}\r\n", removed.count()).into()
        }
        ["KEYS", pattern] => {
            let prefix = pattern.strip_suffix('*').unwrap().replace('\\', "");
            let found: Vec<_> = stored
                .keys()
                .filter(|key| key.starts_with(&prefix))
                .collect();
            let mut answer = format!("*{}\r\n", found.len()).into_bytes();
            answer.extend(found.iter().flat_map(|key| bulk(key.as_bytes())));
            answer
        }
        _ => b"-ERR unknown command\r\n".to_vec(),
    }
}

async fn redis(stored: Stored, commands_per_connection: usize) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let mut stream = BufReader::new(stream);
            let mut is_open = false;
            for _ in 0..commands_per_connection {
                let Some(parts) = read_command(&mut stream).await else {
                    break;
                };
                let answer = answer(&stored, &mut is_open, &parts);
                stream.write_all(&answer).await.unwrap();
            }
        }
    });
    format!("redis://user:p%40ss@{address}/2")
}

#[test]
fn values_are_kept_on_redis() {
    run(async {
        for commands_per_connection in [3, usize::MAX] {
            let stored = Stored::default();
            stored.lock().unwrap().insert("other".into(), b"1".to_vec());
            let url = redis(stored.clone(), commands_per_connection).await;
            let kv = redis_kv().key_prefix("a[b]:").url(url);
            let db = database(&database_kv()).await;
            check(&*kv.connect(db).await.unwrap()).await;
            assert_eq!(stored.lock().unwrap().len(), 1);
        }
    });
}

#[test]
fn values_are_kept_on_a_real_redis() {
    run(async {
        if env::var("REDIS_URL").is_err() {
            return;
        }
        let kv = redis_kv().key_prefix("cargohold-test:");
        let db = database(&database_kv()).await;
        check(&*kv.connect(db).await.unwrap()).await;
    });
}

#[test]
fn redis_errors_are_told() {
    run(async {
        let db = database(&database_kv()).await;
        let error = redis_kv().url("http://localhost").connect(db.clone()).await;
        assert!(error.err().unwrap().is("InvalidConfiguration"));

        let url = redis(Stored::default(), usize::MAX).await;
        let kv = redis_kv().url(url.replace("p%40ss", "wrong"));
        let error = kv.connect(db).await.unwrap().keys().await.unwrap_err();
        assert_eq!(error.message, "Redis: NOAUTH Authentication required.");
    });
}
