import * as apiSdk from '$lib/api';
import type { HighlightWithNoteResponse } from '$lib/api';

export type ReaderHighlightInput = {
	text_content: string;
	color: string;
	start_offset: number;
	end_offset: number;
	chapter_id?: string;
	source_locator?: { type: 'text_quote'; prefix?: string; suffix?: string };
};

// Realtime highlight events arrive in bursts (create + note + tag); one reload covers them.
const REALTIME_RELOAD_DEBOUNCE_MS = 250;

export class ReaderHighlightsController {
	items = $state<HighlightWithNoteResponse[]>([]);
	#reloadTimer: ReturnType<typeof setTimeout> | undefined;

	constructor(private readonly documentId: () => string) {}

	async create(data: ReaderHighlightInput): Promise<string | null> {
		try {
			const { data: created } = await apiSdk.createHighlight({
				path: { document_id: this.documentId() },
				body: {
					text_content: data.text_content,
					color: data.color,
					locator: {
						type: 'html' as const,
						start_offset: data.start_offset,
						end_offset: data.end_offset
					},
					source_locator: data.source_locator
				}
			});
			if (!created) return null;
			this.items = [...this.items, { ...created, note: null, tags: [] }];
			return created.id;
		} catch {
			return null;
		}
	}

	async remove(highlightId: string) {
		try {
			await apiSdk.deleteHighlight({ path: { highlight_id: highlightId } });
			this.items = this.items.filter((highlight) => highlight.id !== highlightId);
		} catch {
			// The highlight stays visible, which matches the server state.
		}
	}

	async changeColor(highlightId: string, color: string) {
		try {
			const { data: updated } = await apiSdk.patchHighlight({
				path: { highlight_id: highlightId },
				body: { color }
			});
			if (updated) {
				this.items = this.items.map((highlight) =>
					highlight.id === highlightId ? { ...highlight, color: updated.color } : highlight
				);
			}
		} catch {
			// The previous colour stays, which matches the server state.
		}
	}

	setTags(highlightId: string, tags: string[]) {
		this.items = this.items.map((highlight) =>
			highlight.id === highlightId ? { ...highlight, tags } : highlight
		);
	}

	scheduleReload() {
		if (this.#reloadTimer) clearTimeout(this.#reloadTimer);
		this.#reloadTimer = setTimeout(() => {
			this.#reloadTimer = undefined;
			void this.#reload();
		}, REALTIME_RELOAD_DEBOUNCE_MS);
	}

	destroy() {
		if (this.#reloadTimer) clearTimeout(this.#reloadTimer);
		this.#reloadTimer = undefined;
	}

	async #reload() {
		const documentId = this.documentId();
		if (!documentId) return;
		try {
			const { data } = await apiSdk.listHighlights({ path: { document_id: documentId } });
			if (data) this.items = data.highlights;
		} catch {
			// Keep current reader state; the next realtime event or reload can recover.
		}
	}
}
