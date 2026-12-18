<script lang="ts">
	import { t } from '$lib/i18n';
	import { chapterLabel, type BookChapter } from './book-chapters';

	interface Props {
		/** The book's chapters in reading order; unused for a PDF. */
		chapters: BookChapter[];
		currentIndex: number;
		totalChapters: number;
		onPrev: () => void;
		onNext: () => void;
		isPdf?: boolean;
	}

	let { chapters, currentIndex, totalChapters, onPrev, onNext, isPdf = false }: Props = $props();

	const position = $derived(chapters.findIndex((e) => e.index === currentIndex));
	const prevEntry = $derived(position > 0 ? chapters[position - 1] : null);
	const nextEntry = $derived(
		position >= 0 && position < chapters.length - 1 ? chapters[position + 1] : null
	);

	const hasPrev = $derived(isPdf ? currentIndex > 0 : prevEntry != null);
	const hasNext = $derived(isPdf ? currentIndex < totalChapters - 1 : nextEntry != null);

	function prevLabel(): string {
		if (isPdf) return hasPrev ? $t('reader_page_label', { values: { number: currentIndex } }) : '';
		return prevEntry ? chapterLabel(prevEntry, position, $t) : '';
	}

	function nextLabel(): string {
		if (isPdf) {
			return hasNext ? $t('reader_page_label', { values: { number: currentIndex + 2 } }) : '';
		}
		return nextEntry ? chapterLabel(nextEntry, position + 2, $t) : '';
	}

	function centerLabel(): string {
		if (isPdf) {
			return $t('reader_page_position', {
				values: { current: currentIndex + 1, total: totalChapters }
			});
		}
		return $t('reader_chapter_position', {
			values: { current: position >= 0 ? position + 1 : currentIndex + 1, total: chapters.length }
		});
	}
</script>

<div class="page-nav">
	<button type="button" class="page-nav-btn prev" disabled={!hasPrev} onclick={onPrev}>
		<svg
			viewBox="0 0 24 24"
			fill="none"
			stroke="currentColor"
			stroke-width="2"
			stroke-linecap="round"
			stroke-linejoin="round"><polyline points="15 18 9 12 15 6" /></svg
		>
		<span class="page-nav-label">{prevLabel()}</span>
	</button>
	<div class="page-nav-center">{centerLabel()}</div>
	<button type="button" class="page-nav-btn next" disabled={!hasNext} onclick={onNext}>
		<span class="page-nav-label">{nextLabel()}</span>
		<svg
			viewBox="0 0 24 24"
			fill="none"
			stroke="currentColor"
			stroke-width="2"
			stroke-linecap="round"
			stroke-linejoin="round"><polyline points="9 18 15 12 9 6" /></svg
		>
	</button>
</div>

<style>
	.page-nav {
		height: 44px;
		min-height: 44px;
		display: flex;
		align-items: center;
		justify-content: space-between;
		padding: 0 16px;
		border-top: 0.5px solid var(--border-primary);
		background: var(--bg-content);
		flex-shrink: 0;
	}

	.page-nav-btn {
		display: flex;
		align-items: center;
		gap: 6px;
		padding: 6px 10px;
		border-radius: 7px;
		border: none;
		background: none;
		cursor: pointer;
		color: var(--text-secondary);
		font-size: 12px;
		font-weight: 500;
		font-family: var(--font-sans);
		transition: all 120ms ease;
		max-width: 280px;
	}

	.page-nav-btn:hover:not(:disabled) {
		background: var(--fill-hover);
		color: var(--text-primary);
	}

	.page-nav-btn:disabled {
		opacity: 0.3;
		cursor: default;
	}

	.page-nav-btn :global(svg) {
		width: 14px;
		height: 14px;
		flex-shrink: 0;
	}

	.page-nav-label {
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}

	.page-nav-center {
		font-size: 12px;
		font-weight: 500;
		color: var(--text-tertiary);
		white-space: nowrap;
		font-family: var(--font-sans);
	}

	/* Mobile keeps the arrows and the position readout; chapter titles yield. */
	@media (max-width: 599px) {
		.page-nav {
			padding: 0 8px;
		}

		.page-nav-label {
			display: none;
		}

		.page-nav-btn {
			padding: 6px 12px;
		}
	}
</style>
