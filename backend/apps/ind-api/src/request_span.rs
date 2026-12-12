use http::Request;
use tracing::Span;

pub(crate) fn request_span<B>(request: &Request<B>) -> Span {
    let request_id = request
        .headers()
        .get("x-request-id")
        .and_then(|value| value.to_str().ok())
        .map(String::from)
        .unwrap_or_else(|| uuid::Uuid::now_v7().to_string());

    // Query strings carry search text and signed-URL signatures, so only the
    // path is recorded.
    tracing::info_span!(
        "http_request",
        method = %request.method(),
        path = %request.uri().path(),
        request_id = %request_id,
    )
}

#[cfg(test)]
mod tests {
    use std::io;
    use std::sync::{Arc, Mutex};

    use http::Request;
    use tracing_subscriber::fmt::MakeWriter;

    use super::request_span;

    #[derive(Clone, Default)]
    struct CapturedLog(Arc<Mutex<Vec<u8>>>);

    impl CapturedLog {
        fn text(&self) -> String {
            String::from_utf8(self.0.lock().expect("log buffer lock").clone())
                .expect("log output is utf-8")
        }
    }

    impl io::Write for CapturedLog {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0
                .lock()
                .expect("log buffer lock")
                .extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl<'a> MakeWriter<'a> for CapturedLog {
        type Writer = CapturedLog;

        fn make_writer(&'a self) -> Self::Writer {
            self.clone()
        }
    }

    #[test]
    fn span_records_the_path_and_never_the_query() {
        let log = CapturedLog::default();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(log.clone())
            .with_ansi(false)
            .finish();

        tracing::subscriber::with_default(subscriber, || {
            let request = Request::builder()
                .uri("/api/v1/assets/exports/exp_1?expires=1765500000&sig=topsecret")
                .body(())
                .expect("request builds");
            request_span(&request).in_scope(|| tracing::info!("handled"));
        });

        let logged = log.text();
        assert!(
            logged.contains("path=/api/v1/assets/exports/exp_1"),
            "span should record the request path, got: {logged}"
        );
        assert!(
            !logged.contains("topsecret") && !logged.contains("expires"),
            "span must not record the query string, got: {logged}"
        );
    }
}
