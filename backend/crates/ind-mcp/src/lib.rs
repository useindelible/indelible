//! The Model Context Protocol face of Indelible: a thin adapter that exposes
//! the application ports HTTP already uses as MCP tools.

mod access;
mod errors;
mod server;
mod tools;

pub use access::McpCaller;
pub use server::{McpHttpService, McpPorts, McpServer, http_service};
