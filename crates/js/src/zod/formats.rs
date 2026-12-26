use crate::{Pattern, pattern};

type Format = (&'static str, &'static Pattern);

macro_rules! formats {
    ($($name:ident: $pattern:literal,)+) => {
        $(pub fn $name() -> Format {
            (stringify!($name), pattern!($pattern))
        })+

        pub fn known(name: &str, pattern: &str) -> Option<&'static str> {
            let known = [$((stringify!($name), $name()),)+ ("emoji", emoji()), ("uuidv4", uuidv4())];
            let mut known = known.into_iter();
            known
                .find(|(_, (own, known))| *own == name && known.to_string() == pattern)
                .map(|(method, _)| method)
        }
    };
}

formats! {
    cuid: "^[cC][0-9a-z]{6,}$",
    cuid2: "^[0-9a-z]+$",
    date: r"^(?:(?:\d\d[2468][048]|\d\d[13579][26]|\d\d0[48]|[02468][048]00|[13579][26]00)-02-29|\d{4}-(?:(?:0[13578]|1[02])-(?:0[1-9]|[12]\d|3[01])|(?:0[469]|11)-(?:0[1-9]|[12]\d|30)|(?:02)-(?:0[1-9]|1\d|2[0-8])))$",
    datetime: r"^(?:(?:\d\d[2468][048]|\d\d[13579][26]|\d\d0[48]|[02468][048]00|[13579][26]00)-02-29|\d{4}-(?:(?:0[13578]|1[02])-(?:0[1-9]|[12]\d|3[01])|(?:0[469]|11)-(?:0[1-9]|[12]\d|30)|(?:02)-(?:0[1-9]|1\d|2[0-8])))T(?:(?:[01]\d|2[0-3]):[0-5]\d:[0-5]\d(?:\.\d+)?(?:Z))$",
    duration: r"^P(?:(\d+W)|(?!.*W)(?=\d|T\d)(\d+Y)?(\d+M)?(\d+D)?(T(?=\d)(\d+H)?(\d+M)?(\d+([.,]\d+)?S)?)?)$",
    e164: r"^\+[1-9]\d{6,14}$",
    email: r"^(?:[A-Za-z0-9_'+\-]+\.)*[A-Za-z0-9_'+\-]*[A-Za-z0-9_+-]@(?:[A-Za-z0-9][A-Za-z0-9\-]*\.)+[A-Za-z]{2,}$",
    guid: "^([0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12})$",
    ipv4: r"^(?:(?:25[0-5]|2[0-4][0-9]|1[0-9][0-9]|[1-9][0-9]|[0-9])\.){3}(?:25[0-5]|2[0-4][0-9]|1[0-9][0-9]|[1-9][0-9]|[0-9])$",
    ksuid: "^[A-Za-z0-9]{27}$",
    nanoid: "^[a-zA-Z0-9_-]{21}$",
    time: r"^(?:[01]\d|2[0-3]):[0-5]\d(?::[0-5]\d(?:\.\d+)?)?$",
    ulid: "^[0-7][0-9A-HJKMNP-TV-Za-hjkmnp-tv-z]{25}$",
    uuid: "^([0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[1-8][0-9a-fA-F]{3}-[89abAB][0-9a-fA-F]{3}-[0-9a-fA-F]{12}|00000000-0000-0000-0000-000000000000|ffffffff-ffff-ffff-ffff-ffffffffffff)$",
    xid: "^[0-9a-vA-V]{20}$",
}

pub fn emoji() -> Format {
    let pattern = pattern!(
        r"^(?=[\s\S]*[\p{Extended_Pictographic}\p{Regional_Indicator}\u20E3])[\p{Extended_Pictographic}\p{Emoji_Component}]+$",
        "u"
    );
    ("emoji", pattern)
}

pub fn uuidv4() -> Format {
    let pattern = pattern!(
        "^([0-9a-fA-F]{8}-[0-9a-fA-F]{4}-4[0-9a-fA-F]{3}-[89abAB][0-9a-fA-F]{3}-[0-9a-fA-F]{12})$"
    );
    ("uuid", pattern)
}

pub fn label(format: &str) -> &str {
    match format {
        "date" => "ISO date",
        "datetime" => "ISO datetime",
        "duration" => "ISO duration",
        "e164" => "E.164 number",
        "email" => "email address",
        "guid" => "GUID",
        "ipv4" => "IPv4 address",
        "ksuid" => "KSUID",
        "mac" => "MAC address",
        "time" => "ISO time",
        "ulid" => "ULID",
        "url" => "URL",
        "uuid" => "UUID",
        "uuidv4" => "UUIDv4",
        "uuidv6" => "UUIDv6",
        "xid" => "XID",
        format => format,
    }
}
