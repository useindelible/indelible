import blockElements from './block-elements.json';

const BLOCK_ELEMENTS: ReadonlySet<string> = new Set(blockElements);
const COLLAPSIBLE_WHITESPACE = /^[ \t\n\r\f]*$/;

export interface LayoutRules {
	/** Whether the element is laid out as a block. */
	isBlock: (element: Element) => boolean;
	/** Whether text inside the element keeps its whitespace, as in `pre`. */
	keepsWhitespace: (element: Element) => boolean;
}

/** Layout as the HTML defaults give it, read from the markup alone. */
export const DEFAULT_LAYOUT: LayoutRules = {
	isBlock: (element) => BLOCK_ELEMENTS.has(element.localName),
	keepsWhitespace: (element) => element.closest('pre, textarea') !== null
};

/**
 * Whitespace-only text the browser does not draw: it sits at the start or end of a
 * block, between a block and anything else, or after a line break. A highlight mark
 * around it would paint an empty line, so highlighters leave it unwrapped; it still
 * counts in the text index, so offsets do not move.
 */
export function isCollapsedWhitespace(node: Text, layout: LayoutRules = DEFAULT_LAYOUT): boolean {
	if (!COLLAPSIBLE_WHITESPACE.test(node.data)) return false;
	const parent = node.parentElement;
	if (parent && layout.keepsWhitespace(parent)) return false;
	return (
		touchesBlockEdge(node, 'previousSibling', layout) ||
		touchesBlockEdge(node, 'nextSibling', layout)
	);
}

function touchesBlockEdge(
	node: Node,
	direction: 'previousSibling' | 'nextSibling',
	layout: LayoutRules
): boolean {
	let current: Node = node;
	for (;;) {
		let sibling = current[direction];
		while (sibling && isTransparent(sibling)) sibling = sibling[direction];
		if (sibling) {
			if (!isElement(sibling)) return false;
			return sibling.localName === 'br' || layout.isBlock(sibling);
		}
		const parent: Node | null = current.parentNode;
		if (!parent || !isElement(parent)) return true;
		if (layout.isBlock(parent)) return true;
		current = parent;
	}
}

function isTransparent(node: Node): boolean {
	if (node.nodeType === Node.COMMENT_NODE) return true;
	return node.nodeType === Node.TEXT_NODE && COLLAPSIBLE_WHITESPACE.test((node as Text).data);
}

// Not `instanceof Element`: a page's nodes can come from another window's realm.
function isElement(node: Node): node is Element {
	return node.nodeType === Node.ELEMENT_NODE;
}
