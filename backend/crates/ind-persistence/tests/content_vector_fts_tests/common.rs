use chrono::Utc;
use ind_domain::{ContentVector, ContentVectorId, DocumentId, SearchSectionKind, UserId};

fn embedding() -> Vec<f32> {
    let mut embedding = vec![0.0; 768];
    embedding[0] = 1.0;
    embedding
}

pub(super) fn vector(
    user_id: UserId,
    document_id: DocumentId,
    chunk_index: i32,
    content: &str,
    search_config: &str,
) -> ContentVector {
    ContentVector {
        id: ContentVectorId::new(),
        document_id,
        user_id,
        embedding_model: "test-model".into(),
        embedding_dim: 768,
        section_kind: SearchSectionKind::Item,
        section_key: String::new(),
        chunk_index,
        content: content.into(),
        token_count: content.split_whitespace().count() as i32,
        search_config: search_config.into(),
        embedding: embedding(),
        created_at: Utc::now(),
    }
}
