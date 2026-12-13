use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use rmcp::model::CallToolRequestParams;
use rmcp::service::RunningService;
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
use rmcp::{RoleClient, ServiceExt};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::config::Target;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Long enough for the slowest tool call, a search that waits on an embedding provider.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(120);

/// A connection to one instance's MCP endpoint, signed in with an API key.
pub struct Session {
    client: RunningService<RoleClient, ()>,
}

impl Session {
    pub async fn connect(target: &Target) -> Result<Self> {
        let config = StreamableHttpClientTransportConfig::with_uri(format!("{}/mcp", target.url))
            .auth_header(target.key.clone());
        // Without limits a server that stops answering hangs the command for good.
        // Redirects are not followed: the key is for this address and no other.
        let http = reqwest::Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(REQUEST_TIMEOUT)
            .pool_max_idle_per_host(0)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .context("could not set up the HTTP client")?;
        let client =
            ().serve(StreamableHttpClientTransport::with_client(http, config))
                .await
                .map_err(|error| {
                    anyhow!(
                        "could not connect to {}: {error}. Check the address, that the API key \
                     is valid, and that the instance serves MCP.",
                        target.url
                    )
                })?;
        Ok(Self { client })
    }

    /// The tools this key may call, which is how the server says what the key allows.
    pub async fn tool_names(&self) -> Result<Vec<String>> {
        let tools = self
            .client
            .list_all_tools()
            .await
            .context("could not list the available tools")?;
        Ok(tools
            .into_iter()
            .map(|tool| tool.name.to_string())
            .collect())
    }

    pub async fn call<I: Serialize, O: DeserializeOwned>(
        &self,
        tool: &str,
        input: &I,
    ) -> Result<O> {
        let serde_json::Value::Object(arguments) = serde_json::to_value(input)? else {
            bail!("{tool} takes an object");
        };
        let result = self
            .client
            .call_tool(CallToolRequestParams::new(tool.to_owned()).with_arguments(arguments))
            .await
            .map_err(|error| anyhow!("{tool} failed: {error}"))?;

        if result.is_error == Some(true) {
            let reason: Vec<&str> = result
                .content
                .iter()
                .filter_map(|block| block.as_text())
                .map(|text| text.text.as_str())
                .collect();
            bail!("{}", reason.join("\n"));
        }
        let structured = result
            .structured_content
            .ok_or_else(|| anyhow!("{tool} returned no result"))?;
        serde_json::from_value(structured)
            .with_context(|| format!("{tool} returned a result this version does not understand"))
    }

    pub async fn close(self) {
        // A failed goodbye changes nothing: every request has already been answered.
        let _ = self.client.cancel().await;
    }
}
