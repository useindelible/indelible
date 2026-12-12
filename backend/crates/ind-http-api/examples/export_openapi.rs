use std::env;
use std::fs;
use std::path::PathBuf;

use ind_http_api::{openapi_document, public_api_document};

const USAGE: &str = "usage: export_openapi [--public] <output-path>";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut public = false;
    let mut output_path = None;
    for argument in env::args().skip(1) {
        if argument == "--public" {
            public = true;
        } else if output_path.is_none() {
            output_path = Some(PathBuf::from(argument));
        } else {
            return Err(USAGE.into());
        }
    }
    let output_path = output_path.ok_or(USAGE)?;

    let spec = if public {
        public_api_document()?
    } else {
        openapi_document()?
    };
    fs::write(output_path, serde_json::to_vec_pretty(&spec)?)?;

    Ok(())
}
