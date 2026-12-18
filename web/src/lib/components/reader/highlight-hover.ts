import { visiblePart, type Box } from './floating-position';

export interface HighlightHover {
	highlightId: string;
	clientX: number;
	clientY: number;
	/** The hovered line of the highlight, in window coordinates. */
	anchor: Box;
	/** The part of the reading area inside the window. */
	bounds: Box;
}

const MENUS = '.highlight-context-menu, .highlight-tag-picker';

/**
 * Calls `onEnter` when the pointer moves onto a highlight in `container`, and `onLeave`
 * when it moves off one to anything but another highlight or the highlight menus.
 * Returns the function that stops watching.
 */
export function watchHighlightHover(
	container: HTMLElement,
	onEnter: (hover: HighlightHover) => void,
	onLeave: () => void
): () => void {
	const handleMouseOver = (event: MouseEvent) => {
		const target = event.target as HTMLElement;
		if (target.closest(MENUS)) return;
		const highlightEl = target.closest<HTMLElement>('[data-highlight-id]');
		const highlightId = highlightEl?.dataset.highlightId;
		if (!highlightEl || !highlightId) return;

		const { clientX, clientY } = event;
		const line =
			Array.from(highlightEl.getClientRects()).find(
				(rect) => clientY >= rect.top && clientY <= rect.bottom
			) ?? highlightEl.getBoundingClientRect();
		const area = container.closest('.content-area')?.getBoundingClientRect() ?? line;
		onEnter({
			highlightId,
			clientX,
			clientY,
			anchor: { left: clientX, right: clientX, top: line.top, bottom: line.bottom },
			bounds: visiblePart(area, { width: window.innerWidth, height: window.innerHeight })
		});
	};

	const handleMouseOut = (event: MouseEvent) => {
		const target = event.target as HTMLElement;
		const next = event.relatedTarget as HTMLElement | null;
		if (!target.closest('[data-highlight-id]')) return;
		if (next?.closest('[data-highlight-id]') || next?.closest(MENUS)) return;
		onLeave();
	};

	container.addEventListener('mouseover', handleMouseOver);
	container.addEventListener('mouseout', handleMouseOut);
	return () => {
		container.removeEventListener('mouseover', handleMouseOver);
		container.removeEventListener('mouseout', handleMouseOut);
	};
}
