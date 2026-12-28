import { render, screen } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';

import BookNavBar from '$lib/components/reader/book/BookNavBar.svelte';
import { bookChapters } from '$lib/components/reader/book/book-chapters';
import type { TocEntry } from '$lib/components/reader/book/book-source';
import { locale, setupI18nSync } from '$lib/i18n';
import fr from '$lib/i18n/locales/fr.json';

describe('BookNavBar', () => {
	afterEach(() => locale.set('en'));

	it('keeps every distinct spine in a mixed-depth table of contents', () => {
		const toc: TocEntry[] = [
			{ id: 'opening', title: 'Opening', depth: 1, index: 0 },
			{ id: 'signal', title: 'Signal', depth: 2, index: 1, fragment: 'signal' },
			{ id: 'closing', title: 'Closing', depth: 1, index: 2 }
		];

		render(BookNavBar, {
			props: {
				chapters: bookChapters(toc),
				currentIndex: 1,
				totalChapters: 3,
				onPrev: vi.fn(),
				onNext: vi.fn()
			}
		});

		expect(screen.getByText('2 of 3 chapters')).toBeTruthy();
		expect(screen.getByText('Ch. 1: Opening')).toBeTruthy();
		expect(screen.getByText('Ch. 3: Closing')).toBeTruthy();
	});

	it('uses the navigable chapter number when the active spine starts with a section heading', () => {
		const toc: TocEntry[] = [
			{
				id: 'section-setup',
				title: 'Setup',
				depth: 1,
				index: 0
			},
			{
				id: 'chapter-answers',
				title: 'Answers',
				depth: 2,
				index: 0
			},
			{
				id: 'chapter-structure',
				title: 'Structure',
				depth: 2,
				index: 1
			}
		];

		render(BookNavBar, {
			props: {
				chapters: bookChapters(toc),
				currentIndex: 0,
				totalChapters: 2,
				onPrev: vi.fn(),
				onNext: vi.fn()
			}
		});

		expect(screen.getByText('1 of 2 chapters')).toBeTruthy();
		expect(screen.queryByText('0 of 2 chapters')).toBeNull();
	});

	it('renders the chapter position in the active locale', () => {
		setupI18nSync({ fr }, 'fr');
		const toc: TocEntry[] = [
			{ id: 'opening', title: 'Opening', depth: 1, index: 0 },
			{ id: 'signal', title: 'Signal', depth: 1, index: 1 }
		];

		render(BookNavBar, {
			props: {
				chapters: bookChapters(toc),
				currentIndex: 0,
				totalChapters: 2,
				onPrev: vi.fn(),
				onNext: vi.fn()
			}
		});

		expect(screen.getByText('1 sur 2 chapitres')).toBeTruthy();
	});

	it('counts and names a chapter the table of contents leaves out', () => {
		const toc: TocEntry[] = [
			{ id: 'opening', title: 'Opening', depth: 1, index: 0 },
			{ id: 'closing', title: 'Closing', depth: 1, index: 2 }
		];
		const stored = [
			{ index: 0, href: 'opening.xhtml', title: 'Opening' },
			{ index: 1, href: 'interlude.xhtml', title: '' },
			{ index: 2, href: 'closing.xhtml', title: 'Closing' }
		];

		render(BookNavBar, {
			props: {
				chapters: bookChapters(toc, stored),
				currentIndex: 0,
				totalChapters: 3,
				onPrev: vi.fn(),
				onNext: vi.fn()
			}
		});

		expect(screen.getByText('1 of 3 chapters')).toBeTruthy();
		expect(screen.getByText('Chapter 2')).toBeTruthy();
	});

	it('names no page before the first or after the last page of a PDF', () => {
		const first = render(BookNavBar, {
			props: {
				chapters: [],
				currentIndex: 0,
				totalChapters: 2,
				onPrev: vi.fn(),
				onNext: vi.fn(),
				isPdf: true
			}
		});
		expect(screen.queryByText('Page 0')).toBeNull();
		expect(screen.getByText('Page 2')).toBeTruthy();
		first.unmount();

		render(BookNavBar, {
			props: {
				chapters: [],
				currentIndex: 1,
				totalChapters: 2,
				onPrev: vi.fn(),
				onNext: vi.fn(),
				isPdf: true
			}
		});
		expect(screen.queryByText('Page 3')).toBeNull();
		expect(screen.getByText('Page 1')).toBeTruthy();
	});
});
