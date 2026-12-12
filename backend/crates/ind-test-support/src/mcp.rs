use serde_json::{Value, json};

use crate::AuthedClient;

impl AuthedClient<'_> {
    fn mcp_request(&self, method: &str, params: Value) -> reqwest::RequestBuilder {
        let body = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
        self.request(reqwest::Method::POST, "/mcp")
            .header(
                reqwest::header::ACCEPT,
                "application/json, text/event-stream",
            )
            .json(&body)
    }

    /// Sends one MCP request to `/mcp` the way a Streamable HTTP client does.
    pub async fn mcp(&self, method: &str, params: Value) -> reqwest::Response {
        self.send(self.mcp_request(method, params)).await
    }

    /// The same request as a page on `origin` would send it from a browser.
    pub async fn mcp_from_origin(
        &self,
        origin: &str,
        method: &str,
        params: Value,
    ) -> reqwest::Response {
        self.send(
            self.mcp_request(method, params)
                .header(reqwest::header::ORIGIN, origin),
        )
        .await
    }

    /// The JSON-RPC reply to one MCP request: its `result` or its `error`.
    pub async fn mcp_reply(&self, method: &str, params: Value) -> Result<Value, Value> {
        let response = self.mcp(method, params).await;
        let status = response.status();
        let text = response.text().await.expect("MCP response body");
        assert!(
            status.is_success(),
            "MCP {method} returned {status}: {text}"
        );
        let mut reply: Value = serde_json::from_str(&text)
            .unwrap_or_else(|error| panic!("MCP {method} reply is not JSON ({error}): {text}"));
        match reply.get_mut("error").map(Value::take) {
            Some(error) => Err(error),
            None => Ok(reply["result"].take()),
        }
    }

    pub async fn mcp_tool_names(&self) -> Vec<String> {
        let listed = self
            .mcp_reply("tools/list", json!({}))
            .await
            .expect("tools/list");
        listed["tools"]
            .as_array()
            .expect("tools array")
            .iter()
            .map(|tool| tool["name"].as_str().expect("tool name").to_owned())
            .collect()
    }

    /// Calls a tool. `Ok` holds its structured output; `Err` holds the message
    /// of a tool-level failure or of a protocol error.
    pub async fn mcp_call(&self, tool: &str, arguments: Value) -> Result<Value, String> {
        let result = self
            .mcp_reply("tools/call", json!({"name": tool, "arguments": arguments}))
            .await
            .map_err(|error| error["message"].as_str().unwrap_or_default().to_owned())?;
        if result["isError"] == json!(true) {
            return Err(result["content"][0]["text"]
                .as_str()
                .unwrap_or_default()
                .to_owned());
        }
        Ok(result["structuredContent"].clone())
    }
}
