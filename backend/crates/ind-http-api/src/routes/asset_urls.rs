//! Client-facing asset URL projection.
//!
//! Every asset URL placed in a response body points at the API origin,
//! regardless of `asset_serving_mode`. The mode only changes how the asset
//! proxy answers a GET (stream vs redirect to a presigned URL), so clients
//! never need to know which mode the server runs and response bodies can
//! never leak an internal object-store endpoint. Keeping projection here,
//! out of `ind-application`, is what makes that enforceable.

use std::time::{SystemTime, UNIX_EPOCH};

use ind_application::ports::ExportLinks;
use ind_auth::ExportLinkSigner;
use ind_domain::{ArchiveAssetKind, DocumentId, LibraryExportId};

pub fn document_asset_url(
    base_url: &str,
    document_id: DocumentId,
    kind: ArchiveAssetKind,
) -> String {
    format!(
        "{}/api/v1/assets/documents/{document_id}/{kind}",
        base_url.trim_end_matches('/')
    )
}

/// URL for an internal avatar key of the form `usr_<id>/avatars/<file>`.
pub fn avatar_url(base_url: &str, avatar_key: &str) -> String {
    format!(
        "{}/api/v1/assets/{avatar_key}",
        base_url.trim_end_matches('/')
    )
}

/// Download links for finished library exports: an API-origin URL carrying its own
/// expiry and signature.
pub struct SignedExportLinks {
    base_url: String,
    signer: ExportLinkSigner,
}

impl SignedExportLinks {
    pub fn new(base_url: &str, server_secret: &[u8]) -> Self {
        Self {
            base_url: base_url.trim_end_matches('/').to_owned(),
            signer: ExportLinkSigner::new(server_secret),
        }
    }
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

impl ExportLinks for SignedExportLinks {
    fn download_url(&self, export_id: LibraryExportId) -> String {
        let (expires, signature) = self.signer.sign(export_id, unix_now());
        format!(
            "{}/api/v1/assets/exports/{export_id}?expires={expires}&sig={signature}",
            self.base_url
        )
    }

    fn verify(&self, export_id: LibraryExportId, expires: u64, signature: &str) -> bool {
        self.signer
            .verify(export_id, expires, signature, unix_now())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_export_link_verifies_with_the_values_it_carries() {
        let links = SignedExportLinks::new("https://read.example/", b"secret");
        let export_id = LibraryExportId::new();
        let url = links.download_url(export_id);
        let (path, query) = url.split_once('?').expect("link has a query");
        assert_eq!(
            path,
            format!("https://read.example/api/v1/assets/exports/{export_id}")
        );
        let (expires, signature) = query
            .strip_prefix("expires=")
            .and_then(|rest| rest.split_once("&sig="))
            .expect("link carries expiry then signature");
        let expires: u64 = expires.parse().expect("expiry is a number");
        assert!(links.verify(export_id, expires, signature));
        assert!(!links.verify(LibraryExportId::new(), expires, signature));
    }

    #[test]
    fn document_asset_url_targets_the_asset_proxy() {
        let id: DocumentId = "doc_019624b8-7a2e-7f52-a5b7-111111111111"
            .parse()
            .expect("valid document id");
        assert_eq!(
            document_asset_url("http://api.example/", id, ArchiveAssetKind::ReadableHtml),
            format!("http://api.example/api/v1/assets/documents/{id}/readable_html")
        );
    }

    #[test]
    fn avatar_url_embeds_the_owner_scoped_key() {
        assert_eq!(
            avatar_url("http://api.example", "usr_abc/avatars/a.png"),
            "http://api.example/api/v1/assets/usr_abc/avatars/a.png"
        );
    }
}
