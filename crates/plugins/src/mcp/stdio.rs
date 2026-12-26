use std::{
    env,
    io::{BufRead, Write, stdin, stdout},
    sync::Arc,
    thread,
};

use cargohold_contracts::{Api, Command, CommandArgs, Error, ReqParts, RequestOptions, Result};
use cargohold_js::stringify;
use http::{HeaderMap, HeaderValue, header::AUTHORIZATION};
use tokio::sync::mpsc::channel;

use super::{Setup, access::authorize, endpoint::is_development, messages, server::Server};

pub(super) const COMMAND: &str = "payload-mcp";

pub(super) fn command(setup: Arc<Setup>) -> Command {
    Command::new("Serve MCP over stdin and stdout.").handler(move |args: CommandArgs| {
        let setup = setup.clone();
        async move { serve(setup, args).await }
    })
}

fn override_access() -> Result<bool> {
    match env::var("PAYLOAD_MCP_OVERRIDE_ACCESS")
        .unwrap_or_default()
        .as_str()
    {
        "true" if is_development() => Ok(true),
        "true" => Err(Error::internal(
            "PAYLOAD_MCP_OVERRIDE_ACCESS is only available in development.",
        )),
        "" | "false" => Ok(false),
        _ => Err(Error::internal(
            "PAYLOAD_MCP_OVERRIDE_ACCESS must be \"true\" or \"false\".",
        )),
    }
}

async fn serve(setup: Arc<Setup>, args: CommandArgs) -> Result<()> {
    let cms = args.cms().await?;
    let override_access = override_access()?;
    let mut headers = HeaderMap::new();
    if let Ok(authorization) = env::var("PAYLOAD_MCP_AUTHORIZATION") {
        let value = HeaderValue::from_str(&authorization);
        let value = value.map_err(|error| Error::internal(error.to_string()))?;
        headers.insert(AUTHORIZATION, value);
    }
    let req = cms.request(RequestOptions::default());
    let req = req.with(|parts: &mut ReqParts| {
        parts.api = Api::Mcp;
        parts.headers = Arc::new(headers);
    });
    let mcp = authorize(&setup, &req, override_access, false).await?;
    let req = req.with(|parts| parts.user = mcp.user.clone());

    let (sender, mut lines) = channel(1);
    thread::spawn(move || {
        for line in stdin().lock().lines().map_while(std::result::Result::ok) {
            if sender.blocking_send(line).is_err() {
                break;
            }
        }
    });
    while let Some(line) = lines.recv().await {
        let server = |era| Server::new(setup.clone(), mcp.clone(), req.clone(), era);
        if let Some(answer) = messages::answer_line(server, &line).await? {
            let mut output = stdout().lock();
            writeln!(output, "{}", stringify(&answer))?;
            output.flush()?;
        }
    }
    Ok(())
}
