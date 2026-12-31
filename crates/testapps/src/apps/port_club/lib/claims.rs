use cargohold::{
    BoxFuture, Document, Error, Req, Result, TransactionId, Value,
    js::{
        Assign, Connections, Js, as_int_n, as_uint_n, big_int, big_multiply, commit_transaction,
        init_transaction, join_lists, kill_transaction, log, run_async, sql,
    },
};

pub fn key_of(name: Option<&Value>) -> Result<i128> {
    let mut key: i128 = 14695981039346656037;
    for letter in name.each().iter() {
        key = as_uint_n(
            64,
            big_multiply(
                key ^ big_int(letter.code_point_at(0).defined_or(0).kept_number())?,
                1099511628211,
            )?,
        )?;
    }
    Ok(as_int_n(64, key))
}

async fn claim(req: &Req, id: Option<TransactionId>, names: Option<&Value>) -> Result<()> {
    let session = req.cms.drizzle_session(id.as_ref());
    let Some(session) = session else {
        return Err(Error::internal("Nothing is open"));
    };
    for name in join_lists([names.cloned()]).sorted_as_texts().each().iter() {
        session
            .execute(sql(
                "SELECT pg_advisory_xact_lock($1::bigint)",
                [Some(Value::from(key_of(Some(name))?.to_string()))],
            ))
            .await?;
    }
    Ok(())
}

pub async fn claiming<'f>(
    req: &Req,
    names: Option<&Value>,
    work: impl Fn(Req) -> BoxFuture<'f, Result<Option<Value>>> + Send + Sync + 'f,
) -> Result<Option<Value>> {
    let mut req = req.clone();
    let outer = req.transaction.clone();
    if outer.is_some() {
        claim(&req, outer.clone(), names).await?;
        return work(req.clone()).await;
    }
    let own = req.cms.db.begin_transaction().await?;
    let Some(own) = own else {
        return Err(Error::internal("No transactions"));
    };
    req = req.with(|parts| parts.transaction = Some(own.clone()));
    match run_async(async {
        claim(&req, Some(own.clone()), names).await?;
        let result = work(req.clone()).await?;
        req.cms.commit_transaction(&own).await?;
        Ok(result)
    })
    .await
    {
        Ok(value) => Ok(value),
        Err(error) => {
            log::info(format!("Gave back {}", names.join(", ").to_text()));
            req.cms.rollback_transaction(&own).await?;
            Err(error)
        }
    }
}

pub async fn together<'f>(
    req: &Req,
    work: impl Fn(Req) -> BoxFuture<'f, Result<Option<Value>>> + Send + Sync + 'f,
) -> Result<Option<Value>> {
    let mut req = req.clone();
    let is_own = init_transaction(&mut req).await?;
    match run_async(async {
        let result = work(req.clone()).await?;
        if is_own {
            commit_transaction(&mut req).await?;
        }
        Ok(Some(Value::from(
            Document::new()
                .with("isOwn", is_own)
                .with("result", &result),
        )))
    })
    .await
    {
        Ok(value) => Ok(value),
        Err(error) => {
            if is_own {
                kill_transaction(&mut req).await?;
            }
            Err(error)
        }
    }
}
