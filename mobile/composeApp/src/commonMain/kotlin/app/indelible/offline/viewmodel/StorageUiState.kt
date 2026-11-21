package app.indelible.offline.viewmodel

import app.indelible.core.offline.CatalogEntry
import app.indelible.core.offline.OutboxKind
import app.indelible.core.storage.DEFAULT_OFFLINE_CAP_BYTES

enum class ChangeStatus { PENDING, RETRYING, FAILED, BLOCKED, SUPERSEDED }

/** A queued change as the Storage screen lists it; [blocked] are the changes waiting on this failed create. */
data class PendingChange(
    val id: String,
    val kind: OutboxKind,
    val documentTitle: String?,
    val status: ChangeStatus,
    val error: String?,
    val createdAt: Long,
    val detail: String? = null,
    val blocked: List<PendingChange> = emptyList(),
    /** Its outbox rows in send order; a document's reading events are many rows but one change. */
    val rowIds: List<String> = listOf(id),
) {
    val canRetry: Boolean get() = status == ChangeStatus.FAILED
}

data class StorageUiState(
    val capBytes: Long = DEFAULT_OFFLINE_CAP_BYTES,
    val kept: List<CatalogEntry> = emptyList(),
    val cached: List<CatalogEntry> = emptyList(),
    val changes: List<PendingChange> = emptyList(),
    /** A full disk is holding automatic copies back until something on the device goes. */
    val autoCachePaused: Boolean = false,
    val queueRead: Boolean = false,
) {
    val keptBytes: Long get() = kept.sumOf { it.bytes }

    val cachedBytes: Long get() = cached.sumOf { it.bytes }

    val usedBytes: Long get() = keptBytes + cachedBytes

    val itemCount: Int get() = kept.size + cached.size

    val keptOverCap: Boolean get() = keptBytes > capBytes

    val queuedChanges: Int
        get() = changes.flatMap { listOf(it) + it.blocked }.count { it.status != ChangeStatus.SUPERSEDED }

    /** Null until the queue has been read once, so a warning that depends on it cannot be skipped by being early. */
    val waitingChanges: Int? get() = queuedChanges.takeIf { queueRead }
}
