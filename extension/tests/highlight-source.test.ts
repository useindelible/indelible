import { describe, expect, it } from 'vitest'

import {
  findBestTextMatch,
  normalizeForMatch,
  readText,
  resolveTextAnchor,
} from '../../shared/highlight-source'

describe('normalizeForMatch', () => {
  it('collapses whitespace and keeps span maps', () => {
    const r = normalizeForMatch('a  b\n\nc')
    expect(r.text).toBe('a b c')
    expect(r.starts).toEqual([0, 1, 3, 4, 6])
    expect(r.ends).toEqual([1, 3, 4, 6, 7])
  })

  it('drops bracketed citations and attributes them to the preceding character', () => {
    const r = normalizeForMatch('form.[35] French')
    expect(r.text).toBe('form. French')
    expect(r.ends[4]).toBe('form.[35]'.length)
  })

  it('drops bare renumbered citations glued to sentence punctuation', () => {
    const r = normalizeForMatch('drawers.39 The notes')
    expect(r.text).toBe('drawers. The notes')
    expect(r.ends[7]).toBe('drawers.39'.length)
  })

  it('drops a mid-sentence bare citation the same way as a bracketed one', () => {
    expect(normalizeForMatch('final form.39 french theorist').text).toBe(
      'final form. french theorist',
    )
    expect(normalizeForMatch('final form.[35] french theorist').text).toBe(
      'final form. french theorist',
    )
  })

  it('keeps decimals, versions, section numbers and unglued numbers', () => {
    expect(normalizeForMatch('version 3.14 released').text).toBe('version 3.14 released')
    expect(normalizeForMatch('Section 2.3 covers').text).toBe('Section 2.3 covers')
    expect(normalizeForMatch('pp. 12 and').text).toBe('pp. 12 and')
    expect(normalizeForMatch('in 1980.').text).toBe('in 1980.')
    expect(normalizeForMatch('Call 911. Then').text).toBe('Call 911. Then')
  })

  it('drops chained citations and interlanguage markers', () => {
    expect(normalizeForMatch('(IMEC).43 44 Louis-Jean').text).toBe('(IMEC). Louis-Jean')
    expect(normalizeForMatch('(IMEC).[43][44] Louis-Jean').text).toBe('(IMEC). Louis-Jean')
    expect(normalizeForMatch('Paul Chavigny [fr]. Sertillanges').text).toBe(
      'Paul Chavigny. Sertillanges',
    )
  })

  it('treats a citation cut by the selection edge as a citation', () => {
    expect(normalizeForMatch('invention of wikis.[5').text).toBe('invention of wikis.')
    expect(normalizeForMatch('5] In the 1990s').text).toBe('In the 1990s')
    expect(
      findBestTextMatch('the invention of wikis.5 Use in', 'invention of wikis.[5'),
    ).toBeDefined()
  })

  it('removes a space before an apostrophe and folds quotes and dashes', () => {
    expect(normalizeForMatch("Sertillanges ' book").text).toBe("Sertillanges' book")
    expect(normalizeForMatch('“Card file” – it’s').text).toBe(`"Card file" - it's`)
  })
})

describe('findBestTextMatch / resolveTextAnchor', () => {
  const page = 'Intro. Paxson filed notes daily.[34] The notes were ordered. End.'

  it('matches reader text with a renumbered bare citation and covers the page citation', () => {
    const m = findBestTextMatch(page, 'Paxson filed notes daily.39 The notes were ordered.')!
    expect(page.slice(m.start, m.end)).toBe('Paxson filed notes daily.[34] The notes were ordered.')
  })

  it('matches across an inserted space before an apostrophe', () => {
    const src = "Antonin Sertillanges ' book The Life"
    const m = findBestTextMatch(src, "Sertillanges' book")!
    expect(src.slice(m.start, m.end)).toBe("Sertillanges ' book")
  })

  it('uses context to pick among repeats', () => {
    const src = 'Alpha target. Beta target.'
    expect(findBestTextMatch(src, 'target', { prefix: 'Beta', suffix: '.' })!.start).toBe(
      src.lastIndexOf('target'),
    )
  })

  it('context outranks a badly drifted offset', () => {
    const src = 'Alpha target. ' + 'filler text. '.repeat(200) + 'Beta target.'
    const m = findBestTextMatch(src, 'target', { offset: 6, prefix: 'Beta', suffix: '.' })!
    expect(m.start).toBe(src.lastIndexOf('target'))
  })

  it('uses the nearest offset only when the runner-up is clearly farther', () => {
    const far = 'Alpha target. ' + 'filler text. '.repeat(10) + 'Beta target.'
    expect(findBestTextMatch(far, 'target', { offset: far.lastIndexOf('target') - 5 })!.start).toBe(
      far.lastIndexOf('target'),
    )
    expect(
      findBestTextMatch('Alpha target. Beta target.', 'target', { offset: 20 }),
    ).toBeUndefined()
  })

  it('does not equate real numbers that only look like citations', () => {
    expect(findBestTextMatch('Temperature:43 degrees', 'Temperature:42 degrees')).toBeUndefined()
    expect(findBestTextMatch('See Fig.3 Details', 'See Fig.2 Details')).toBeUndefined()
    expect(
      resolveTextAnchor('Temperature:43 degrees', {
        text: 'Temperature:42 degrees',
        hint: { start: 0, end: 22 },
      }),
    ).toEqual({ kind: 'missing' })
    expect(findBestTextMatch('final form.[35] French', 'final form.40 French')).toBeDefined()
    expect(findBestTextMatch('(IMEC).[43][44] Louis', '(IMEC).43 44 Louis')).toBeDefined()
  })

  it('covers a leading citation in the matched span', () => {
    const m = findBestTextMatch('x [35] Intro y', '[40] Intro')!
    expect('x [35] Intro y'.slice(m.start, m.end)).toBe('[35] Intro')
  })

  it('uses offset and suffix hints to pick the right long passage by its ends', () => {
    const filler = 'lorem ipsum dolor sit amet consectetur adipiscing elit sed do eiusmod tempor '
    const passage = filler + 'a caption (image) sits here ' + filler + 'the end of it.'
    const page = 'A. ' + passage + ' First tail. B. ' + passage + ' Second tail.'
    const second = page.lastIndexOf(passage)
    const quote = filler + 'a caption sits here ' + filler + 'the end of it.'
    const r = resolveTextAnchor(page, {
      text: quote,
      context: { offset: second, suffix: 'Second tail.' },
    })
    expect(r).toMatchObject({ kind: 'placed', via: 'ends', start: second })
    expect(resolveTextAnchor(page, { text: quote })).toEqual({ kind: 'ambiguous' })
  })

  it('maps a leading dropped citation into the first character span', () => {
    const r = normalizeForMatch('[40] Intro')
    expect(r.text).toBe('Intro')
    expect(r.starts[0]).toBe(0)
    expect(r.dropped).toMatchObject([{ at: 0, from: 0, to: 4, value: '40', bracketed: true }])
  })

  it('refuses to guess between unhinted repeats', () => {
    expect(findBestTextMatch('Alpha target. Beta target.', 'target')).toBeUndefined()
    expect(resolveTextAnchor('Alpha target. Beta target.', { text: 'target' })).toEqual({
      kind: 'ambiguous',
    })
  })

  it('anchors a long quote by its ends when the middle drifted', () => {
    const filler = 'lorem ipsum dolor sit amet consectetur adipiscing elit sed do eiusmod tempor '
    const page =
      'Intro. ' +
      filler.repeat(3) +
      'middle with [fr] marker and a caption ' +
      filler.repeat(3) +
      'the end of it. Outro.'
    const quote = filler.repeat(3) + 'middle with marker ' + filler.repeat(3) + 'the end of it.'
    const r = resolveTextAnchor(page, { text: quote })
    expect(r).toMatchObject({ kind: 'placed', via: 'ends' })
    if (r.kind !== 'placed') return
    expect(page.slice(r.start, r.end).startsWith('lorem ipsum')).toBe(true)
    expect(page.slice(r.start, r.end).endsWith('the end of it.')).toBe(true)
  })

  it('accepts a hint whose text still matches, falls back when it does not', () => {
    const src = 'Alpha target. Beta target.'
    expect(
      resolveTextAnchor(src, { text: 'Beta target', hint: { start: 14, end: 25 } }),
    ).toMatchObject({ kind: 'placed', via: 'hint' })
    expect(
      resolveTextAnchor(src, { text: 'Beta target', hint: { start: 0, end: 11 } }),
    ).toMatchObject({ kind: 'placed', via: 'search', start: 14 })
    expect(resolveTextAnchor(src, { text: 'absent' })).toEqual({ kind: 'missing' })
  })
})

describe('breaks', () => {
  const index = { text: 'ends.Next oneThen', runs: [], breaks: [5, 13] }

  it('part words in comparison where no whitespace does', () => {
    expect(normalizeForMatch(index.text, index.breaks).text).toBe('ends. Next one Then')
    expect(normalizeForMatch('a\nb', [1, 2]).text).toBe('a b')
    expect(normalizeForMatch(index.text).text).toBe('ends.Next oneThen')
  })

  it('read as a line break in text taken from the page', () => {
    expect(readText(index, 0, index.text.length)).toBe('ends.\nNext one\nThen')
    expect(readText(index, 5, 13)).toBe('Next one')
    expect(readText({ text: 'a\nb', runs: [], breaks: [1, 2] }, 0, 3)).toBe('a\nb')
  })

  it('let a matching stored position win without a search', () => {
    const text = 'oneThen. oneThen.'
    const breaks = [3, 12]
    const at = (start: number, end: number, quote: string) =>
      resolveTextAnchor(text, { text: quote, hint: { start, end } }, breaks)
    expect(at(9, 16, 'one\nThen')).toEqual({ kind: 'placed', start: 9, end: 16, via: 'hint' })
    expect(at(9, 16, 'oneThen')).toEqual({ kind: 'placed', start: 9, end: 16, via: 'hint' })
    expect(resolveTextAnchor(text, { text: 'one\nThen' }, breaks)).toEqual({ kind: 'ambiguous' })
  })

  it('keep words apart that no break parts', () => {
    expect(resolveTextAnchor('it is nowhere', { text: 'now here' }, [])).toEqual({
      kind: 'missing',
    })
    expect(resolveTextAnchor('it is nowhere', { text: 'now here' }, [9])).toMatchObject({
      kind: 'placed',
      start: 6,
      end: 13,
    })
  })
})
