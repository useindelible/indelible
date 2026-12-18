import {
  boundaryAt,
  buildTextIndex,
  parseDomRangeLocation,
  resolveTextAnchor,
  type AnchorContext,
  type AnchorResolution,
  type SourceLocatorPayload,
  type TextIndex,
} from '../../shared/highlight-source'
import { DEFAULT_LAYOUT, isCollapsedWhitespace, type LayoutRules } from '../../shared/block-gaps'
import { isPageTextNode, rangeToOffsets } from './page-text'

export type { SourceLocatorPayload } from '../../shared/highlight-source'

export interface ProjectedHighlight {
  id?: string
  color?: string
  text_content: string
  source_locator?: SourceLocatorPayload
  context?: AnchorContext
}

export interface ProjectionResult {
  placed: number
  unplaced: number
}

const MARK_ATTR = 'data-indelible-highlight-id'
const STYLE_ID = 'indelible-highlight-projection-style'

// A site may lay out any element as a block, so on a live page the decision reads the
// computed style; the markup defaults apply only where there is no window to ask.
const PAGE_LAYOUT: LayoutRules = {
  isBlock: (element) => {
    const display = element.ownerDocument.defaultView?.getComputedStyle(element).display
    if (!display) return DEFAULT_LAYOUT.isBlock(element)
    return !display.startsWith('inline') && display !== 'contents' && display !== 'none'
  },
  keepsWhitespace: (element) => {
    const whiteSpace = element.ownerDocument.defaultView?.getComputedStyle(element).whiteSpace
    if (!whiteSpace) return DEFAULT_LAYOUT.keepsWhitespace(element)
    return whiteSpace.startsWith('pre') || whiteSpace === 'break-spaces'
  },
}

export function projectHighlights(
  highlights: ProjectedHighlight[],
  doc: Document = document,
): ProjectionResult {
  clearProjectedHighlights(doc)

  const projectable = highlights.filter((highlight) => highlight.text_content.trim().length > 0)
  const result: ProjectionResult = { placed: 0, unplaced: 0 }
  if (projectable.length === 0) return result

  ensureProjectionStyle(doc)

  const root = doc.body ?? doc.documentElement
  const index = buildTextIndex(root, isPageTextNode)
  const resolved = projectable.map((highlight, i) => ({
    highlight,
    i,
    span: resolveHighlightSpan(highlight, index, doc),
  }))
  result.unplaced += resolved.filter((entry) => !entry.span).length

  for (const { highlight, i, span } of resolved) {
    if (!span) continue
    // Wrapping splits text nodes, so each span is mapped on a fresh index; offsets are unaffected.
    const range = spanToRange(buildTextIndex(root, isPageTextNode), span, doc)
    if (range && !range.collapsed && wrapTextRange(range, highlight, i, doc) > 0) {
      result.placed += 1
    } else {
      result.unplaced += 1
    }
  }

  return result
}

export function clearProjectedHighlights(doc: Document = document): void {
  const marks = Array.from(doc.querySelectorAll<HTMLElement>(`[${MARK_ATTR}]`))
  for (const mark of marks) {
    const parent = mark.parentNode
    if (!parent) continue
    while (mark.firstChild) {
      parent.insertBefore(mark.firstChild, mark)
    }
    parent.removeChild(mark)
    parent.normalize()
  }
}

function resolveHighlightSpan(
  highlight: ProjectedHighlight,
  index: TextIndex,
  doc: Document,
): { start: number; end: number } | undefined {
  const hint = hintFromLocation(highlight.source_locator, index, doc)
  const context = highlight.context ?? highlight.source_locator
  const resolution = resolveTextAnchor(
    index.text,
    {
      text: highlight.text_content,
      hint,
      context: context
        ? { offset: context.offset, prefix: context.prefix, suffix: context.suffix }
        : undefined,
    },
    index.breaks,
  )
  report(highlight.id, resolution)
  return resolution.kind === 'placed' ? { start: resolution.start, end: resolution.end } : undefined
}

function report(id: string | undefined, resolution: AnchorResolution): void {
  if (resolution.kind === 'placed' && resolution.via === 'hint') return
  console.debug('[Indelible] highlight anchor', {
    id,
    stage: resolution.kind === 'placed' ? 'search' : resolution.kind,
  })
}

function hintFromLocation(
  locator: SourceLocatorPayload | undefined,
  index: TextIndex,
  doc: Document,
): { start: number; end: number } | undefined {
  if (!locator?.location) return undefined
  const parsed = parseDomRangeLocation(locator.location)
  if (!parsed) return undefined

  const startNode = resolveNodePath(parsed.startPath, doc)
  const endNode = resolveNodePath(parsed.endPath, doc)
  if (!startNode || !endNode) return undefined

  const start = resolveBoundary(startNode, parsed.startOffset, false)
  const end = resolveBoundary(endNode, parsed.endOffset, true)
  if (!start || !end) return undefined

  try {
    const range = doc.createRange()
    range.setStart(start.node, start.offset)
    range.setEnd(end.node, end.offset)
    return rangeToOffsets(index, range)
  } catch {
    return undefined
  }
}

/** Element containers carry a character offset into the element's text, not a child index. */
function resolveBoundary(
  node: Node,
  offset: number,
  preferEnd: boolean,
): { node: Text; offset: number } | undefined {
  if (node.nodeType === Node.TEXT_NODE) {
    const text = node as Text
    return { node: text, offset: Math.min(Math.max(0, offset), text.length) }
  }
  const element = node.nodeType === Node.ELEMENT_NODE ? (node as Element) : node.parentElement
  if (!element) return undefined
  const local = buildTextIndex(element, isPageTextNode)
  return boundaryAt(local.runs, Math.min(Math.max(0, offset), local.text.length), preferEnd)
}

function resolveNodePath(path: string, doc: Document): Node | undefined {
  let current: Node | undefined = doc.documentElement
  if (!path) return current

  for (const rawPart of path.split('/')) {
    if (!current) return undefined
    const index = Number(rawPart)
    if (!Number.isInteger(index) || index < 0) return undefined
    current = current.childNodes[index]
  }

  return current
}

function spanToRange(
  index: TextIndex,
  span: { start: number; end: number },
  doc: Document,
): Range | undefined {
  const start = boundaryAt(index.runs, span.start, false)
  const end = boundaryAt(index.runs, span.end, true)
  if (!start || !end) return undefined

  try {
    const range = doc.createRange()
    range.setStart(start.node, start.offset)
    range.setEnd(end.node, end.offset)
    return range
  } catch {
    return undefined
  }
}

function wrapTextRange(
  range: Range,
  highlight: ProjectedHighlight,
  index: number,
  doc: Document,
): number {
  const root =
    range.commonAncestorContainer.nodeType === Node.TEXT_NODE
      ? range.commonAncestorContainer.parentNode
      : range.commonAncestorContainer
  if (!root) return 0

  const textNodes = collectTextNodesInRange(root, range, doc)
  // Wrapping moves text nodes, which moves the live range's boundaries with them.
  const { startContainer, startOffset, endContainer, endOffset } = range
  let wrapped = 0
  for (const textNode of textNodes.reverse()) {
    const start = textNode === startContainer ? startOffset : 0
    const end = textNode === endContainer ? endOffset : textNode.length
    if (start >= end || isCollapsedWhitespace(textNode, PAGE_LAYOUT)) continue

    wrapTextNodeSlice(textNode, start, end, highlight, index, doc)
    wrapped += 1
  }

  return wrapped
}

function collectTextNodesInRange(root: Node, range: Range, doc: Document): Text[] {
  const nodes: Text[] = []
  const walker = doc.createTreeWalker(root, NodeFilter.SHOW_TEXT, {
    acceptNode(node) {
      if (!isPageTextNode(node as Text)) return NodeFilter.FILTER_REJECT
      return range.intersectsNode(node) ? NodeFilter.FILTER_ACCEPT : NodeFilter.FILTER_REJECT
    },
  })

  let node = walker.nextNode()
  while (node) {
    nodes.push(node as Text)
    node = walker.nextNode()
  }

  return nodes
}

function wrapTextNodeSlice(
  textNode: Text,
  start: number,
  end: number,
  highlight: ProjectedHighlight,
  index: number,
  doc: Document,
): void {
  const parent = textNode.parentNode
  if (!parent) return

  const after = textNode.splitText(end)
  const selected = textNode.splitText(start)
  const mark = doc.createElement('mark')
  mark.setAttribute(MARK_ATTR, highlight.id ?? String(index))
  mark.className = 'indelible-projected-highlight'
  mark.dataset.indelibleHighlightColor = highlight.color ?? 'yellow'
  mark.appendChild(selected)
  parent.insertBefore(mark, after)
}

function ensureProjectionStyle(doc: Document): void {
  if (doc.getElementById(STYLE_ID)) return

  const style = doc.createElement('style')
  style.id = STYLE_ID
  style.textContent = `
    mark.indelible-projected-highlight {
      background: rgba(255, 214, 10, 0.42) !important;
      color: inherit !important;
      border-radius: 2px !important;
      box-shadow: 0 0 0 1px rgba(255, 190, 0, 0.18) !important;
      padding: 0.02em 0 !important;
    }
  `
  ;(doc.head ?? doc.documentElement).appendChild(style)
}
