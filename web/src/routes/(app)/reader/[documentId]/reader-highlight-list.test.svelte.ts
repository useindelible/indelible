import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { HighlightWithNoteResponse } from '$lib/api';

const api = vi.hoisted(() => ({
	createHighlight: vi.fn(),
	deleteHighlight: vi.fn(),
	patchHighlight: vi.fn(),
	listHighlights: vi.fn()
}));

vi.mock('$lib/api', () => api);

import { ReaderHighlightsController } from './reader-highlight-list.svelte';

function highlight(id: string, overrides: Partial<HighlightWithNoteResponse> = {}) {
	return {
		id,
		color: 'yellow',
		text_content: id,
		note: null,
		tags: [],
		...overrides
	} as HighlightWithNoteResponse;
}

const input = { text_content: 'quote', color: 'blue', start_offset: 4, end_offset: 9 };

beforeEach(() => {
	for (const fn of Object.values(api)) fn.mockReset();
});

afterEach(() => {
	vi.useRealTimers();
});

describe('ReaderHighlightsController', () => {
	it('appends a created highlight and returns its id', async () => {
		api.createHighlight.mockResolvedValue({ data: { id: 'hl_1', color: 'blue' } });
		const highlights = new ReaderHighlightsController(() => 'doc_1');

		expect(await highlights.create(input)).toBe('hl_1');

		expect(api.createHighlight).toHaveBeenCalledWith({
			path: { document_id: 'doc_1' },
			body: {
				text_content: 'quote',
				color: 'blue',
				locator: { type: 'html', start_offset: 4, end_offset: 9 },
				source_locator: undefined
			}
		});
		expect(highlights.items).toEqual([{ id: 'hl_1', color: 'blue', note: null, tags: [] }]);
	});

	it('returns null and keeps the list when creation fails', async () => {
		api.createHighlight.mockRejectedValue(new Error('offline'));
		const highlights = new ReaderHighlightsController(() => 'doc_1');

		expect(await highlights.create(input)).toBeNull();
		expect(highlights.items).toEqual([]);
	});

	it('removes, recolours and retags only the targeted highlight', async () => {
		api.deleteHighlight.mockResolvedValue({});
		api.patchHighlight.mockResolvedValue({ data: { id: 'hl_2', color: 'pink' } });
		const highlights = new ReaderHighlightsController(() => 'doc_1');
		highlights.items = [highlight('hl_1'), highlight('hl_2'), highlight('hl_3')];

		await highlights.remove('hl_1');
		await highlights.changeColor('hl_2', 'pink');
		highlights.setTags('hl_3', ['idea']);

		expect(highlights.items.map(({ id, color, tags }) => ({ id, color, tags }))).toEqual([
			{ id: 'hl_2', color: 'pink', tags: [] },
			{ id: 'hl_3', color: 'yellow', tags: ['idea'] }
		]);
	});

	it('coalesces a burst of realtime events into one reload', async () => {
		vi.useFakeTimers();
		api.listHighlights.mockResolvedValue({ data: { highlights: [highlight('hl_9')] } });
		const highlights = new ReaderHighlightsController(() => 'doc_1');

		highlights.scheduleReload();
		highlights.scheduleReload();
		highlights.scheduleReload();
		await vi.advanceTimersByTimeAsync(250);

		expect(api.listHighlights).toHaveBeenCalledTimes(1);
		expect(highlights.items.map((h) => h.id)).toEqual(['hl_9']);
	});

	it('drops a pending reload on destroy', async () => {
		vi.useFakeTimers();
		const highlights = new ReaderHighlightsController(() => 'doc_1');

		highlights.scheduleReload();
		highlights.destroy();
		await vi.advanceTimersByTimeAsync(250);

		expect(api.listHighlights).not.toHaveBeenCalled();
	});
});
