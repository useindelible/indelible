use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use ind_domain::LibraryExportId;
use sha2::Sha256;
use subtle::ConstantTimeEq;

/// How long a download link works. Long enough to start the download, short enough that
/// a link copied out of a transcript or a proxy log is soon worthless.
pub const EXPORT_LINK_TTL_SECS: u64 = 15 * 60;

const KEY_CONTEXT: &[u8] = b"indelible/export-link/v1";

/// Signs the download link of a finished library export, so the file can be fetched by
/// something that holds the link and nothing else: a browser tab, `curl`, an agent's
/// download tool.
#[derive(Clone)]
pub struct ExportLinkSigner {
    key: [u8; 32],
}

impl ExportLinkSigner {
    /// Derives a key used for nothing else, so a signature made here can never pass for
    /// another use of the same server secret.
    pub fn new(server_secret: &[u8]) -> Self {
        let mut key = [0u8; 32];
        #[expect(
            clippy::expect_used,
            reason = "HKDF-SHA256 expand into a fixed 32-byte buffer is well under the 8160-byte cap and cannot fail"
        )]
        Hkdf::<Sha256>::new(None, server_secret)
            .expand(KEY_CONTEXT, &mut key)
            .expect("HKDF expand should succeed for 32-byte key");
        Self { key }
    }

    /// The expiry and signature to put on a link issued at `now` (Unix seconds).
    pub fn sign(&self, export_id: LibraryExportId, now: u64) -> (u64, String) {
        let expires = now + EXPORT_LINK_TTL_SECS;
        (expires, self.signature(export_id, expires))
    }

    pub fn verify(
        &self,
        export_id: LibraryExportId,
        expires: u64,
        signature: &str,
        now: u64,
    ) -> bool {
        let expected = self.signature(export_id, expires);
        let matches: bool = signature.as_bytes().ct_eq(expected.as_bytes()).into();
        matches && now <= expires
    }

    fn signature(&self, export_id: LibraryExportId, expires: u64) -> String {
        #[expect(
            clippy::expect_used,
            reason = "HMAC-SHA256 accepts a key of any length; new_from_slice never returns Err"
        )]
        let mut mac = Hmac::<Sha256>::new_from_slice(&self.key).expect("HMAC accepts any key size");
        mac.update(format!("{export_id}:{expires}").as_bytes());
        hex::encode(mac.finalize().into_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_works_only_for_its_export_until_it_expires() {
        let signer = ExportLinkSigner::new(b"server secret");
        let export_id = LibraryExportId::new();
        let (expires, signature) = signer.sign(export_id, 1_000);
        assert_eq!(expires, 1_000 + EXPORT_LINK_TTL_SECS);

        assert!(signer.verify(export_id, expires, &signature, expires));
        for (id, expires, signature, now, why) in [
            (
                export_id,
                expires,
                signature.as_str(),
                expires + 1,
                "expired",
            ),
            (
                LibraryExportId::new(),
                expires,
                signature.as_str(),
                1_000,
                "another export",
            ),
            (
                export_id,
                expires + 60,
                signature.as_str(),
                1_000,
                "extended expiry",
            ),
            (export_id, expires, "", 1_000, "no signature"),
        ] {
            assert!(!signer.verify(id, expires, signature, now), "{why}");
        }
        let other = ExportLinkSigner::new(b"another secret");
        assert!(!other.verify(export_id, expires, &signature, 1_000));
    }
}
