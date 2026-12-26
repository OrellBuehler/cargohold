use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use cargohold_contracts::{
    Document, DocumentExt, Field, FieldKind, Id, Result, SanitizedCollection, SaveToJwt, Value,
    document, to_json,
};

use crate::{encoding::now, keyring::Keyring};

const VERSION: i64 = 1;
const RESERVED: [&str; 6] = ["collection", "email", "exp", "iat", "id", "sid"];

pub(crate) struct Token {
    pub text: String,
    pub exp: i64,
}

pub(crate) struct Claims {
    pub collection: String,
    pub id: Id,
    pub sid: Option<String>,
}

fn encode(value: &Document) -> Result<String> {
    Ok(URL_SAFE_NO_PAD.encode(to_json(value)?))
}

fn decode(text: &str) -> Option<Document> {
    serde_json::from_slice(&URL_SAFE_NO_PAD.decode(text).ok()?).ok()
}

pub(crate) fn sign(keyring: &Keyring, mut claims: Document, expiration: i64) -> Result<Token> {
    let issued = now() / 1000;
    let exp = issued + expiration;
    claims.insert("iat".into(), issued.into());
    claims.insert("exp".into(), exp.into());
    let header = document! { "alg": "HS256", "authVersion": VERSION, "typ": "JWT" };
    let message = format!("{}.{}", encode(&header)?, encode(&claims)?);
    let signature = URL_SAFE_NO_PAD.encode(keyring.sign(message.as_bytes())?);
    Ok(Token {
        text: format!("{message}.{signature}"),
        exp,
    })
}

pub(crate) fn verify(keyring: &Keyring, token: &str) -> Result<Option<Claims>> {
    let Some((message, signature)) = token.rsplit_once('.') else {
        return Ok(None);
    };
    let Ok(signature) = URL_SAFE_NO_PAD.decode(signature) else {
        return Ok(None);
    };
    if !keyring.is_signed(message.as_bytes(), &signature)? {
        return Ok(None);
    }
    Ok(read(message))
}

fn read(message: &str) -> Option<Claims> {
    let (header, claims) = message.split_once('.')?;
    let (header, claims) = (decode(header)?, decode(claims)?);
    let seconds = |name: &str| {
        claims
            .get(name)
            .map(|time| time.as_f64().unwrap_or(f64::NAN))
    };
    let current = (now() / 1000) as f64;
    let is_valid = header.text("alg") == Some("HS256")
        && header.get("authVersion").and_then(Value::as_i64) == Some(VERSION)
        && !header.contains_key("crit")
        && seconds("exp").is_none_or(|exp| exp > current)
        && seconds("nbf").is_none_or(|nbf| nbf <= current);
    if !is_valid {
        return None;
    }
    let sid = match claims.get("sid") {
        None => None,
        Some(sid) => Some(sid.as_str()?).filter(|sid| !sid.is_empty()),
    };
    Some(Claims {
        collection: claims.text("collection")?.into(),
        id: claims.id()?,
        sid: sid.map(Into::into),
    })
}

pub(crate) fn expiration(token: &str) -> Option<i64> {
    decode(token.split('.').nth(1)?)?.get("exp")?.as_i64()
}

pub(crate) fn claims(
    collection: &SanitizedCollection,
    user: &Document,
    email: Option<Value>,
    sid: Option<&str>,
) -> Document {
    let mut claims = Document::new();
    collect(&collection.fields, user, &mut claims);
    claims.retain(|name, _| !RESERVED.contains(&name.as_str()));
    claims.extend(user.get("id").map(|id| ("id".into(), id.clone())));
    claims.insert("collection".into(), collection.slug.as_str().into());
    claims.extend(email.map(|email| ("email".into(), email)));
    claims.extend(sid.map(|sid| ("sid".into(), sid.into())));
    claims
}

fn collect(fields: &[Field], data: &Document, claims: &mut Document) {
    for field in fields {
        let is_group = matches!(field.kind, FieldKind::Group(_) | FieldKind::Tab(_));
        let is_layout = matches!(
            field.kind,
            FieldKind::Collapsible(_) | FieldKind::Row(_) | FieldKind::Tabs(_)
        );
        let name = field.name().filter(|_| !is_layout);
        let Some(name) = name else {
            if is_group || is_layout {
                collect(field.fields(), data, claims);
            }
            continue;
        };
        let claim = match &field.save_to_jwt {
            Some(SaveToJwt::As(claim)) => Some(claim.as_str()),
            Some(SaveToJwt::Enabled(true)) => Some(name),
            Some(SaveToJwt::Enabled(false)) | None => None,
        };
        if is_group {
            let group = data.get(name).and_then(Value::as_object);
            let group = group.cloned().unwrap_or_default();
            if let Some(claim) = claim {
                let mut nested = group.clone();
                collect(field.fields(), &group, &mut nested);
                claims.insert(claim.into(), nested.into());
            } else {
                collect(field.fields(), &group, claims);
            }
            continue;
        }
        if !field.affects_data() || field.save_to_jwt.is_none() {
            continue;
        }
        claims.shift_remove(name);
        if let Some(claim) = claim {
            claims.shift_remove(claim);
            claims.extend(data.get(name).map(|value| (claim.into(), value.clone())));
        }
    }
}

#[cfg(test)]
mod tests {
    use cargohold_contracts::{Collection, group, row, tab, tabs, text};

    use super::*;

    const PAYLOAD: &str = "eyJhbGciOiJIUzI1NiIsImF1dGhWZXJzaW9uIjoxLCJ0eXAiOiJKV1QifQ.eyJpZCI6MSwiY29sbGVjdGlvbiI6InVzZXJzIiwiZW1haWwiOiJkZXZAcGF5bG9hZGNtcy5jb20iLCJzaWQiOiJhYmMiLCJpYXQiOjE3MDAwMDAwMDAsImV4cCI6NDAwMDAwMDAwMH0.1VmGy08tVoZE7rfvoLzTgVVBvW8szTrd2UGhs8qD-jk";

    fn keyring() -> Keyring {
        Keyring::new(["TEST_SECRET"]).unwrap()
    }

    #[test]
    fn tokens_of_payload_are_accepted() {
        let claims = verify(&keyring(), PAYLOAD).unwrap().unwrap();
        assert_eq!(claims.collection, "users");
        assert_eq!(claims.id, Id::Number(1));
        assert_eq!(claims.sid.as_deref(), Some("abc"));
        assert_eq!(expiration(PAYLOAD), Some(4_000_000_000));

        let changed = PAYLOAD.replace("jk", "jg");
        assert!(verify(&keyring(), &changed).unwrap().is_none());
        let other = Keyring::new(["other"]).unwrap();
        assert!(verify(&other, PAYLOAD).unwrap().is_none());
    }

    #[test]
    fn own_tokens_are_checked() {
        let claims = document! { "id": "a", "collection": "users" };
        for (claims, expiration, is_valid) in [
            (claims.clone(), 10, true),
            (claims.clone(), 0, false),
            (document! { "id": null, "collection": "users" }, 10, false),
            (document! { "id": 1 }, 10, false),
            (
                document! { "id": 1, "collection": "users", "sid": 1 },
                10,
                false,
            ),
        ] {
            let token = sign(&keyring(), claims, expiration).unwrap();
            assert_eq!(verify(&keyring(), &token.text).unwrap().is_some(), is_valid);
            assert_eq!(super::expiration(&token.text), Some(token.exp));
        }
    }

    #[test]
    fn unsigned_header_versions_are_rejected() {
        let header = encode(&document! { "alg": "HS256", "typ": "JWT" }).unwrap();
        let body = encode(&document! { "id": 1, "collection": "users" }).unwrap();
        let message = format!("{header}.{body}");
        let signature = URL_SAFE_NO_PAD.encode(keyring().sign(message.as_bytes()).unwrap());
        let token = format!("{message}.{signature}");
        assert!(verify(&keyring(), &token).unwrap().is_none());
    }

    #[test]
    fn claims_follow_save_to_jwt() {
        let collection = Collection::new("users")
            .field(text("role").save_to_jwt())
            .field(text("secret"))
            .field(text("exp").save_to_jwt())
            .field(row().field(text("team").save_to_jwt_as("t")))
            .field(
                group("profile")
                    .save_to_jwt()
                    .field(text("name").save_to_jwt_as("n"))
                    .field(text("city"))
                    .field(text("street").leave_out_of_jwt()),
            )
            .field(group("other").field(text("kept").save_to_jwt()))
            .field(tabs().tab(tab("tab").field(text("inner").save_to_jwt())));
        let user = document! {
            "id": 1,
            "role": "admin",
            "secret": "x",
            "exp": 1,
            "team": "a",
            "profile": { "name": "N", "city": "C", "street": "S" },
            "other": { "kept": true },
            "tab": { "inner": 2 },
        };
        let collection = collection.into();
        let without_groups = claims(&collection, &document! { "id": 1 }, None, None);
        assert_eq!(without_groups["id"], 1);
        assert_eq!(without_groups.get("email"), None);
        assert_eq!(
            Value::Object(claims(&collection, &user, Some("a@b.c".into()), Some("s"))),
            cargohold_contracts::json!({
                "role": "admin",
                "t": "a",
                "profile": { "city": "C", "n": "N" },
                "kept": true,
                "inner": 2,
                "id": 1,
                "collection": "users",
                "email": "a@b.c",
                "sid": "s",
            })
        );
    }
}
