import {
	boundaryAt,
	buildTextIndex,
	readText,
	resolveTextAnchor,
	type AnchorContext,
	type TextRun
} from '../../../../../shared/highlight-source';
import blockElements from '../../../../../shared/block-elements.json';

const CONTEXT_CHARS = 80;

export interface SelectionOffsets {
	text: string;
	startOffset: number;
	endOffset: number;
	prefix?: string;
	suffix?: string;
}

export interface HighlightAnchor {
	id: string;
	color: string;
	text_content: string;
	locator?: { start_offset: number; end_offset: number } | null;
	context?: AnchorContext;
}

export interface ResolvedHighlightRanges {
	ranges: HighlightRange[];
	unplaced: number;
}

/**
 * Calculates character offsets of the current selection relative to the
 * text content of a container element. Walks the DOM tree to find the
 * character position within the container's flattened text.
 */
export function getSelectionOffsets(containerEl: HTMLElement): SelectionOffsets | null {
	const selection = window.getSelection();
	if (!selection || selection.isCollapsed || selection.rangeCount === 0) return null;

	const range = selection.getRangeAt(0);
	if (!containerEl.contains(range.startContainer) || !containerEl.contains(range.endContainer)) {
		return null;
	}

	const text = selection.toString().trim();
	if (!text) return null;

	const startOffset = getCharOffset(containerEl, range.startContainer, range.startOffset);
	const endOffset = getCharOffset(containerEl, range.endContainer, range.endOffset);

	if (startOffset === -1 || endOffset === -1) return null;

	const page = buildTextIndex(containerEl, shouldIndexReaderTextNode);
	const prefix = readText(page, Math.max(0, startOffset - CONTEXT_CHARS), startOffset).trim();
	const suffix = readText(page, endOffset, endOffset + CONTEXT_CHARS).trim();
	return {
		text,
		startOffset,
		endOffset,
		prefix: prefix || undefined,
		suffix: suffix || undefined
	};
}

export function resolveHighlightRanges(
	containerEl: HTMLElement,
	anchors: HighlightAnchor[]
): ResolvedHighlightRanges {
	const index = buildTextIndex(containerEl, shouldIndexReaderTextNode);
	const ranges: HighlightRange[] = [];
	let unplaced = 0;
	for (const anchor of anchors) {
		const locator = anchor.locator;
		const resolution = resolveTextAnchor(
			index.text,
			{
				text: anchor.text_content,
				hint: locator ? { start: locator.start_offset, end: locator.end_offset } : undefined,
				context: anchor.context
			},
			index.breaks
		);
		if (resolution.kind === 'placed') {
			ranges.push({
				id: anchor.id,
				color: anchor.color,
				startOffset: resolution.start,
				endOffset: resolution.end
			});
			if (resolution.via === 'search') {
				console.debug('[reader] highlight placed by search', { id: anchor.id });
			}
		} else {
			unplaced += 1;
			console.debug('[reader] highlight not placed', { id: anchor.id, stage: resolution.kind });
		}
	}
	return { ranges, unplaced };
}

function shouldIndexReaderTextNode(node: Text): boolean {
	return node.parentElement?.closest('.hl-body-tag') === null;
}

function getCharOffset(container: HTMLElement, node: Node, offset: number): number {
	const index = buildTextIndex(container, shouldIndexReaderTextNode);
	const run = index.runs.find((candidate) => candidate.node === node);
	if (run) return run.start + Math.min(offset, run.node.length);

	return -1;
}

export interface HighlightRange {
	id: string;
	color: string;
	startOffset: number;
	endOffset: number;
}

/**
 * Applies highlight marks to text nodes within a container based on
 * character offsets. Clears existing highlights first, then wraps
 * matching ranges in <mark> elements.
 */
export function applyHighlights(containerEl: HTMLElement, highlights: HighlightRange[]): void {
	clearHighlights(containerEl);

	if (highlights.length === 0) return;

	const sorted = [...highlights].sort((a, b) => a.startOffset - b.startOffset);

	for (const hl of sorted) {
		wrapRange(containerEl, hl);
	}
}

function clearHighlights(containerEl: HTMLElement): void {
	const marks = containerEl.querySelectorAll('mark[data-highlight-id]');
	marks.forEach((mark) => {
		const parent = mark.parentNode;
		if (!parent) return;
		while (mark.firstChild) {
			parent.insertBefore(mark.firstChild, mark);
		}
		parent.removeChild(mark);
		parent.normalize();
	});
}

function wrapRange(containerEl: HTMLElement, hl: HighlightRange): void {
	const index = buildTextIndex(containerEl, shouldIndexReaderTextNode);
	const nodesToWrap = runsInRange(index.runs, hl.startOffset, hl.endOffset);

	for (const { node, start, end } of nodesToWrap) {
		if (isCollapsedWhitespace(node)) continue;
		const mark = document.createElement('mark');
		mark.className = `highlight-${hl.color}`;
		mark.dataset.highlightId = hl.id;
		mark.style.cursor = 'pointer';

		if (start === 0 && end === node.length) {
			node.parentNode?.insertBefore(mark, node);
			mark.appendChild(node);
		} else {
			const wrappedText = node.splitText(start);
			const afterText = wrappedText.splitText(end - start);
			wrappedText.parentNode?.insertBefore(mark, wrappedText);
			mark.appendChild(wrappedText);
			void afterText;
		}
	}
}

// Tailwind's preflight lays out media and embeds as blocks too, so whitespace beside
// them collapses as it does beside a paragraph.
const BLOCK_ELEMENTS: ReadonlySet<string> = new Set([
	...blockElements,
	'audio',
	'canvas',
	'embed',
	'iframe',
	'img',
	'object',
	'svg',
	'video'
]);

const COLLAPSIBLE_WHITESPACE = /^[ \t\n\r\f]*$/;

/**
 * Whitespace-only text the browser does not draw: it sits at the start or end of a
 * block, or between a block and anything else. A mark around it would paint an empty
 * line. Decided from the markup alone, so the answer does not depend on layout.
 */
function isCollapsedWhitespace(node: Text): boolean {
	if (!COLLAPSIBLE_WHITESPACE.test(node.data)) return false;
	if (node.parentElement?.closest('pre, textarea')) return false;
	return touchesBlockEdge(node, 'previousSibling') || touchesBlockEdge(node, 'nextSibling');
}

function touchesBlockEdge(node: Node, direction: 'previousSibling' | 'nextSibling'): boolean {
	let current: Node = node;
	for (;;) {
		let sibling = current[direction];
		while (sibling && isTransparent(sibling)) sibling = sibling[direction];
		if (sibling) {
			if (!(sibling instanceof Element)) return false;
			return sibling.localName === 'br' || BLOCK_ELEMENTS.has(sibling.localName);
		}
		const parent: Node | null = current.parentNode;
		if (!(parent instanceof Element)) return true;
		if (BLOCK_ELEMENTS.has(parent.localName)) return true;
		current = parent;
	}
}

function isTransparent(node: Node): boolean {
	if (node.nodeType === Node.COMMENT_NODE) return true;
	return node.nodeType === Node.TEXT_NODE && COLLAPSIBLE_WHITESPACE.test((node as Text).data);
}

function runsInRange(
	runs: TextRun[],
	startOffset: number,
	endOffset: number
): { node: Text; start: number; end: number }[] {
	const start = boundaryAt(runs, startOffset, false);
	const end = boundaryAt(runs, endOffset, true);
	if (!start || !end || startOffset >= endOffset) return [];

	return runs
		.filter((run) => run.end > startOffset && run.start < endOffset)
		.map((run) => ({
			node: run.node,
			start: Math.max(0, startOffset - run.start),
			end: Math.min(run.node.length, endOffset - run.start)
		}));
}

/**
 * Returns the total character length of text content within a container,
 * used for calculating percentage positions of highlights.
 */
export function getTotalTextLength(containerEl: HTMLElement): number {
	return buildTextIndex(containerEl, shouldIndexReaderTextNode).text.length;
}
