import { render, screen } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { DocumentListEntry } from '$lib/api';

const api = vi.hoisted(() => ({
	listHighlights: vi.fn(),
	getDocumentEntryNote: vi.fn()
}));

vi.mock('$app/navigation', () => ({ goto: vi.fn() }));
vi.mock('$app/paths', () => ({ resolve: (path: string) => path }));
vi.mock('$lib/api', () => api);

import NotebookTab from '$lib/components/library/NotebookTab.svelte';

function item(id: string, overrides: Partial<DocumentListEntry> = {}): DocumentListEntry {
	return {
		id,
		document_id: id,
		title: 'A saved book',
		item_type: 'book',
		progress_percent: 0,
		...overrides
	} as DocumentListEntry;
}

beforeEach(() => {
	api.listHighlights.mockReset().mockResolvedValue({ data: { highlights: [] } });
	api.getDocumentEntryNote.mockReset().mockResolvedValue({ data: undefined });
});

describe('NotebookTab', () => {
	it('does not refetch when the same document is refreshed', async () => {
		const rendered = render(NotebookTab, { props: { item: item('doc_1') } });
		expect(await screen.findByText(/No highlights yet/)).toBeTruthy();

		await rendered.rerender({ item: item('doc_1', { progress_percent: 12 }) });

		expect(screen.queryAllByText(/^Loading/)).toHaveLength(0);
		expect(api.listHighlights).toHaveBeenCalledTimes(1);
		expect(api.getDocumentEntryNote).toHaveBeenCalledTimes(1);
	});

	it('refetches when a different document is selected', async () => {
		const rendered = render(NotebookTab, { props: { item: item('doc_1') } });
		await screen.findByText(/No highlights yet/);

		await rendered.rerender({ item: item('doc_2') });

		expect(api.listHighlights).toHaveBeenLastCalledWith({ path: { document_id: 'doc_2' } });
		expect(api.getDocumentEntryNote).toHaveBeenLastCalledWith({
			path: { document_id: 'doc_2' }
		});
	});
});
