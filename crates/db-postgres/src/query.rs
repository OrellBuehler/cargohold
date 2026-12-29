use std::{error::Error as StdError, future::poll_fn, pin::pin};

use cargohold_contracts::{
    Document, Result, Value,
    db::{Query, QueryResult},
    js_number,
};
use cargohold_sql::{js_numbers, value_text};
use futures_core::Stream;
use tokio_postgres::{
    Client, Row,
    types::{FromSql, IsNull, Kind, ToSql, Type, private::BytesMut, to_sql_checked},
};
use tracing::trace;

use crate::pool::{Text, database_error};

const VALUES_AT_A_TIME: usize = 10_000;

const READ_AS_ARRAYS: &[Type] = &[
    Type::BOOL_ARRAY,
    Type::BPCHAR_ARRAY,
    Type::CIDR_ARRAY,
    Type::FLOAT4_ARRAY,
    Type::FLOAT8_ARRAY,
    Type::INET_ARRAY,
    Type::INT2_ARRAY,
    Type::INT4_ARRAY,
    Type::INT8_ARRAY,
    Type::JSON_ARRAY,
    Type::JSONB_ARRAY,
    Type::MACADDR_ARRAY,
    Type::MONEY_ARRAY,
    Type::NUM_RANGE_ARRAY,
    Type::OID_ARRAY,
    Type::TEXT_ARRAY,
    Type::TIMETZ_ARRAY,
    Type::TIME_ARRAY,
    Type::UUID_ARRAY,
    Type::VARCHAR_ARRAY,
];

#[derive(Debug)]
struct Raw<'r>(&'r [u8]);

impl<'r> FromSql<'r> for Raw<'r> {
    fn from_sql(_type: &Type, raw: &'r [u8]) -> Result<Self, Box<dyn StdError + Sync + Send>> {
        Ok(Self(raw))
    }

    fn accepts(_type: &Type) -> bool {
        true
    }
}

impl ToSql for Raw<'_> {
    fn to_sql(
        &self,
        _type: &Type,
        out: &mut BytesMut,
    ) -> Result<IsNull, Box<dyn StdError + Sync + Send>> {
        out.extend_from_slice(self.0);
        Ok(IsNull::No)
    }

    fn accepts(_type: &Type) -> bool {
        true
    }

    to_sql_checked!();
}

type Unread<'r> = (Type, Raw<'r>);
type OwnText<'t, 'r> = &'t mut dyn FnMut(&Type, &'r [u8]) -> String;

pub(crate) async fn query(
    client: &Client,
    in_transaction: bool,
    args: &Query,
) -> Result<QueryResult> {
    let binds: Vec<_> = args.params.iter().map(bind_text).collect();
    trace!(?binds, "{}", args.statement);
    let binds = binds.iter().map(|bind| Text(bind.as_deref()));
    let rows = if in_transaction {
        let types = vec![Type::UNKNOWN; args.params.len()];
        let statement = client.prepare_typed(&args.statement, &types).await;
        let statement = statement.map_err(database_error)?;
        client.query_raw(&statement, binds).await
    } else {
        let binds = binds.map(|bind| (bind, Type::UNKNOWN));
        client.query_typed_raw(&args.statement, binds).await
    };
    let mut stream = pin!(rows.map_err(database_error)?);
    let mut rows = Vec::new();
    while let Some(row) = poll_fn(|cx| stream.as_mut().poll_next(cx)).await {
        rows.push(row.map_err(database_error)?);
    }
    let mut unread = Vec::new();
    let mut documents = read_rows(&rows, &mut |kind, raw| {
        unread.push((kind.clone(), Raw(raw)));
        String::new()
    })?;
    if !unread.is_empty() {
        let mut texts = own_texts(client, &unread).await?.into_iter();
        documents = read_rows(&rows, &mut |_, _| texts.next().unwrap_or_default())?;
    }
    Ok(QueryResult {
        rows: documents,
        row_count: stream.rows_affected().unwrap_or_default(),
    })
}

fn bind_text(value: &Value) -> Option<String> {
    let Value::Array(items) = value else {
        return value_text(value);
    };
    let items = items.iter().map(|item| match bind_text(item) {
        None => "NULL".into(),
        Some(text) if item.is_array() => text,
        Some(text) => format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\"")),
    });
    Some(format!("{{{}}}", items.collect::<Vec<_>>().join(",")))
}

async fn own_texts(client: &Client, unread: &[Unread<'_>]) -> Result<Vec<String>> {
    let mut texts = Vec::with_capacity(unread.len());
    for unread in unread.chunks(VALUES_AT_A_TIME) {
        let formats =
            (1..=unread.len()).map(|number| format!("pg_catalog.format('%s', ${number})"));
        let sql = format!("select array[{}]", formats.collect::<Vec<_>>().join(", "));
        let binds = unread.iter().map(|(kind, raw)| (raw as _, kind.clone()));
        let rows = client.query_typed(&sql, &binds.collect::<Vec<_>>()).await;
        for row in rows.map_err(database_error)? {
            texts.extend(row.try_get::<_, Vec<String>>(0).map_err(database_error)?);
        }
    }
    Ok(texts)
}

fn read_rows<'r>(rows: &'r [Row], own_text: OwnText<'_, 'r>) -> Result<Vec<Document>> {
    let rows = rows.iter().map(|row| {
        let columns = row.columns().iter().enumerate().map(|(index, column)| {
            let raw: Option<Raw<'_>> = row.try_get(index).map_err(database_error)?;
            let value = match raw {
                Some(Raw(raw)) => read(column.type_(), raw, own_text)?,
                None => Value::Null,
            };
            Ok((column.name().to_owned(), value))
        });
        columns.collect()
    });
    rows.collect()
}

fn read<'r>(kind: &Type, raw: &'r [u8], own_text: OwnText<'_, 'r>) -> Result<Value> {
    Ok(match *kind {
        Type::BOOL => (raw == [1]).into(),
        Type::INT2 => i16::from_be_bytes(raw.try_into()?).into(),
        Type::INT4 => i32::from_be_bytes(raw.try_into()?).into(),
        Type::OID => u32::from_be_bytes(raw.try_into()?).into(),
        Type::INT8 => i64::from_be_bytes(raw.try_into()?).to_string().into(),
        Type::FLOAT4 => js_number(f32::from_be_bytes(raw.try_into()?).to_string().parse()?),
        Type::FLOAT8 => js_number(f64::from_be_bytes(raw.try_into()?)),
        Type::JSON => js_numbers(serde_json::from_slice(raw)?),
        Type::JSONB => js_numbers(serde_json::from_slice(raw.get(1..).unwrap_or_default())?),
        Type::TEXT | Type::VARCHAR | Type::BPCHAR | Type::NAME => str::from_utf8(raw)?.into(),
        Type::UUID => uuid(raw.try_into()?).into(),
        Type::VOID => "".into(),
        _ => match kind.kind() {
            Kind::Enum(_) => str::from_utf8(raw)?.into(),
            Kind::Array(item) if READ_AS_ARRAYS.contains(kind) => read_array(item, raw, own_text)?,
            _ => own_text(kind, raw).into(),
        },
    })
}

fn uuid(raw: [u8; 16]) -> String {
    let mut text = format!("{:032x}", u128::from_be_bytes(raw));
    for index in [20, 16, 12, 8] {
        text.insert(index, '-');
    }
    text
}

fn read_array<'r>(kind: &Type, mut raw: &'r [u8], own_text: OwnText<'_, 'r>) -> Result<Value> {
    let dimensions = take_number(&mut raw)?;
    take(&mut raw, 8)?;
    let mut lengths = Vec::new();
    for _ in 0..dimensions {
        lengths.push(take_number(&mut raw)?);
        take(&mut raw, 4)?;
    }
    if lengths.is_empty() {
        return Ok(Value::Array(Vec::new()));
    }
    read_items(kind, &lengths, &mut raw, own_text)
}

fn read_items<'r>(
    kind: &Type,
    lengths: &[i32],
    raw: &mut &'r [u8],
    own_text: OwnText<'_, 'r>,
) -> Result<Value> {
    if let Some((length, inner)) = lengths.split_first() {
        let items = (0..*length).map(|_| read_items(kind, inner, raw, own_text));
        return items.collect();
    }
    match take_number(raw)? {
        -1 => Ok(Value::Null),
        length => read(kind, take(raw, length.try_into()?)?, own_text),
    }
}

fn take<'r>(raw: &mut &'r [u8], length: usize) -> Result<&'r [u8]> {
    let (start, rest) = raw.split_at_checked(length).unwrap_or((raw, &[]));
    *raw = rest;
    Ok(start)
}

fn take_number(raw: &mut &[u8]) -> Result<i32> {
    Ok(i32::from_be_bytes(take(raw, 4)?.try_into()?))
}
