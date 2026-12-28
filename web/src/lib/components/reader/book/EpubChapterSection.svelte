<script lang="ts">
	import '../reader-prose.css';

	interface Props {
		index: number;
		chapterId: string;
		placeholderHeight: number;
	}

	let { index, chapterId, placeholderHeight }: Props = $props();
</script>

<div class="epub-chapter-wrapper" data-chapter-index={index} data-chapter-id={chapterId}>
	<div class="chapter-label"></div>
	<h1 class="chapter-title"></h1>
	<div class="book-body"></div>
	<div class="chapter-placeholder" style:height="{placeholderHeight}px"></div>
</div>

<style>
	.epub-chapter-wrapper {
		padding-bottom: 48px;
		margin-bottom: 48px;
		border-bottom: 1px solid var(--border-primary);
	}

	.epub-chapter-wrapper:last-child {
		border-bottom: none;
		margin-bottom: 0;
	}

	.chapter-label {
		font-size: 12px;
		font-weight: 600;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		color: var(--text-tertiary);
		margin-bottom: 8px;
		font-family: var(--font-sans);
	}

	.chapter-label:empty {
		display: none;
	}

	.chapter-title {
		font-size: 32px;
		font-weight: 700;
		letter-spacing: -0.03em;
		line-height: 1.15;
		color: var(--text-primary);
		margin: 0 0 32px;
		font-family: var(--reader-font-family, var(--font-sans));
	}

	.chapter-title:empty {
		display: none;
	}

	.chapter-placeholder {
		display: flex;
		align-items: center;
		justify-content: center;
	}

	.book-body {
		font-size: var(--reader-font-size, 18px);
		font-weight: 400;
		line-height: var(--reader-line-height, 1.75);
		color: var(--text-primary);
		letter-spacing: -0.01em;
		font-family: var(--reader-font-family, var(--font-sans));
		text-align: var(--reader-text-align, left);
		position: relative;
	}

	.book-body:empty {
		display: none;
	}

	.book-body :global(p) {
		margin-bottom: var(--reader-paragraph-spacing, 1.2em);
	}

	.book-body :global(p:last-child) {
		margin-bottom: 0;
	}

	.book-body :global(img) {
		max-width: 100%;
		height: auto;
		border-radius: 8px;
	}

	.book-body :global(a) {
		color: var(--accent);
		text-decoration: none;
	}

	.book-body :global(a:hover) {
		text-decoration: underline;
	}

	.book-body :global(blockquote) {
		border-left: 3px solid var(--border-secondary);
		padding-left: 16px;
		margin: 1.2em 0;
		color: var(--text-secondary);
	}

	.book-body :global(code) {
		font-family: 'SF Mono', 'Fira Code', 'Menlo', monospace;
		font-size: 0.88em;
		background: var(--fill-hover);
		padding: 2px 5px;
		border-radius: 4px;
	}

	.book-body :global(pre) {
		background: var(--bg-secondary);
		padding: 16px;
		border-radius: 8px;
		overflow-x: auto;
		margin: 1.2em 0;
	}

	.book-body :global(pre code) {
		background: none;
		padding: 0;
	}

	.book-body :global(h2),
	.book-body :global(h3),
	.book-body :global(h4) {
		font-family: var(--reader-font-family, var(--font-sans));
		color: var(--text-primary);
		margin-top: 1.5em;
		margin-bottom: 0.5em;
	}

	.book-body :global(.highlight-yellow) {
		background: var(--highlight-yellow-bg);
		padding: 1px 2px;
		border-radius: 3px;
	}

	.book-body :global(.highlight-blue) {
		background: var(--highlight-blue-bg);
		padding: 1px 2px;
		border-radius: 3px;
	}

	.book-body :global(.highlight-green) {
		background: var(--highlight-green-bg);
		padding: 1px 2px;
		border-radius: 3px;
	}

	.book-body :global(.highlight-pink) {
		background: var(--highlight-pink-bg);
		padding: 1px 2px;
		border-radius: 3px;
	}

	.book-body :global(.highlight-purple) {
		background: var(--highlight-purple-bg);
		padding: 1px 2px;
		border-radius: 3px;
	}

	/* Strip any background/color baked into EPUB HTML so themes always win; highlights keep their colour */
	.book-body :global(*:not(mark[data-highlight-id])) {
		background-color: transparent !important;
	}

	.book-body :global(*) {
		color: inherit;
	}
</style>
