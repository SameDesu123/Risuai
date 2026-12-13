// Flattens the sanitized HTML of a rendered message into blocks of styled text
// runs that the native GPUI chat screen of the desktop wrapper can draw.


export const BOLD = 1
export const ITALIC = 2
export const CODE = 4
export const STRIKE = 8
export const LINK = 16
export const MUTED = 32
export const UNDERLINE = 64
export const QUOTE1 = 128
export const QUOTE2 = 256

/** [text, flags] or [text, flags, '#rrggbb' / '#rrggbbaa'] */
export type Span = [string, number] | [string, number, string]

export interface Block {
    /** p: paragraph, h: heading, code: preformatted, li: list item, hr: rule,
     *  img: image placeholder, sum: summary line of a <details> */
    k: 'p' | 'h' | 'code' | 'li' | 'hr' | 'img' | 'sum'
    s: Span[]
    /** blockquote depth */
    q?: number
    /** heading level, or list depth */
    l?: number
    /** list marker */
    m?: string
    /** enclosing <details> ids, outermost first; the block shows only when all are open */
    f?: number[]
    /** id of the <details> a 'sum' block toggles */
    id?: number
    /** the <details> starts open */
    o?: number
    /** code block language */
    t?: string
}

interface WalkContext {
    flags: number
    color: string
    pre: boolean
    quote: number
    list: { ordered: boolean; next: number; depth: number } | null
    inItem: number
    folds: number[]
}

const SKIP_TAGS = new Set([
    'style', 'script', 'button', 'input', 'select', 'textarea', 'svg', 'iframe', 'audio', 'video',
    'canvas', 'noscript', 'template', 'object', 'embed', 'head', 'title', 'meta', 'link', 'rt', 'rp',
    'datalist', 'option', 'math',
])

const BLOCK_TAGS = new Set([
    'p', 'div', 'section', 'article', 'header', 'footer', 'main', 'aside', 'nav', 'figure',
    'figcaption', 'table', 'thead', 'tbody', 'tfoot', 'caption', 'dl', 'dt', 'dd', 'form',
    'fieldset', 'legend', 'center', 'address', 'hgroup',
])

let colorContext: CanvasRenderingContext2D | null = null

/** Turns any CSS color the browser understands into #rrggbb or #rrggbbaa. */
export function normalizeColor(value: string): string {
    value = (value ?? '').trim()
    if (!value || /^(inherit|initial|unset|revert|currentcolor|transparent)$/i.test(value) || value.includes('var(')) {
        return ''
    }
    colorContext ??= document.createElement('canvas').getContext('2d')
    if (!colorContext) {
        return ''
    }
    const sentinel = '#010203'
    colorContext.fillStyle = sentinel
    colorContext.fillStyle = value
    const result = String(colorContext.fillStyle)
    if (result === sentinel && value.toLowerCase() !== sentinel) {
        return ''
    }
    if (result.startsWith('#')) {
        return result
    }
    const match = result.match(/rgba?\(\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)\s*(?:,\s*([\d.]+)\s*)?\)/)
    if (!match) {
        return ''
    }
    const hex = (n: number) => Math.max(0, Math.min(255, Math.round(n))).toString(16).padStart(2, '0')
    const alpha = match[4] === undefined ? 1 : Number(match[4])
    if (alpha <= 0) {
        return ''
    }
    return '#' + hex(+match[1]) + hex(+match[2]) + hex(+match[3]) + (alpha < 1 ? hex(alpha * 255) : '')
}

function isHidden(el: Element): boolean {
    if (el.hasAttribute('hidden')) {
        return true
    }
    const style = (el as HTMLElement).style
    if (!style) {
        return false
    }
    return style.display === 'none' || style.visibility === 'hidden'
}

/** Flattens sanitized message HTML into blocks of styled text runs. */
export function htmlToBlocks(html: string): Block[] {
    const doc = new DOMParser().parseFromString(html, 'text/html')
    const blocks: Block[] = []
    let current: Block | null = null
    let lastChar = '\n'
    let foldCounter = 0

    const baseBlock = (ctx: WalkContext, kind: Block['k']): Block => {
        const block: Block = { k: kind, s: [] }
        if (ctx.quote) {
            block.q = ctx.quote
        }
        if (ctx.folds.length) {
            block.f = [...ctx.folds]
        }
        return block
    }

    const flush = () => {
        const block = current
        current = null
        lastChar = '\n'
        if (!block) {
            return
        }
        if (block.k !== 'code') {
            while (block.s.length && block.s[0][0].trim() === '') {
                block.s.shift()
            }
            while (block.s.length && block.s[block.s.length - 1][0].trim() === '') {
                block.s.pop()
            }
            if (block.s.length) {
                block.s[0][0] = block.s[0][0].replace(/^\s+/, '')
                const last = block.s[block.s.length - 1]
                last[0] = last[0].replace(/\s+$/, '')
            }
        } else if (block.s.length) {
            const last = block.s[block.s.length - 1]
            last[0] = last[0].replace(/\n+$/, '')
        }
        const hasText = block.s.some((span) => span[0].length > 0)
        if (!hasText && block.k !== 'hr' && block.k !== 'img') {
            return
        }
        blocks.push(block)
    }

    const ensure = (ctx: WalkContext): Block => {
        if (!current) {
            if (ctx.inItem) {
                current = baseBlock(ctx, 'li')
                current.l = ctx.inItem
                current.m = ''
            } else {
                current = baseBlock(ctx, 'p')
            }
        }
        return current
    }

    const pushRun = (ctx: WalkContext, text: string, extraFlags = 0) => {
        if (!text) {
            return
        }
        const block = ensure(ctx)
        const flags = ctx.flags | extraFlags
        const last = block.s[block.s.length - 1]
        if (last && last[1] === flags && (last[2] ?? '') === ctx.color) {
            last[0] += text
        } else if (ctx.color) {
            block.s.push([text, flags, ctx.color])
        } else {
            block.s.push([text, flags])
        }
        lastChar = text[text.length - 1]
    }

    const addText = (ctx: WalkContext, raw: string) => {
        if (ctx.pre) {
            pushRun(ctx, raw)
            return
        }
        let text = raw.replace(/[ \t\n\r\f]+/g, ' ')
        if (text.startsWith(' ') && (lastChar === ' ' || lastChar === '\n' || !current)) {
            text = text.slice(1)
        }
        if (!text) {
            return
        }
        pushRun(ctx, text)
    }

    const walkChildren = (node: Node, ctx: WalkContext) => {
        for (let child = node.firstChild; child; child = child.nextSibling) {
            walk(child, ctx)
        }
    }

    const walk = (node: Node, ctx: WalkContext) => {
        if (node.nodeType === Node.TEXT_NODE) {
            addText(ctx, node.nodeValue ?? '')
            return
        }
        if (node.nodeType !== Node.ELEMENT_NODE) {
            return
        }
        const el = node as Element
        const tag = el.localName
        if (SKIP_TAGS.has(tag) || isHidden(el)) {
            return
        }

        if (el.classList?.contains('katex')) {
            const tex = el.querySelector('annotation')?.textContent
            if (tex) {
                pushRun(ctx, tex, CODE)
                return
            }
        }

        let next: WalkContext = ctx
        const derive = (patch: Partial<WalkContext>) => {
            next = { ...next, ...patch }
        }

        const inlineColor = (el as HTMLElement).style?.color
        if (inlineColor) {
            const color = normalizeColor(inlineColor)
            if (color) {
                derive({ color })
            }
        }
        if (tag === 'font' && el.getAttribute('color')) {
            const color = normalizeColor(el.getAttribute('color') ?? '')
            if (color) {
                derive({ color })
            }
        }

        switch (tag) {
            case 'br':
                if (ctx.pre) {
                    pushRun(ctx, '\n')
                } else {
                    ensure(ctx)
                    pushRun(ctx, '\n')
                }
                return
            case 'b':
            case 'strong':
                derive({ flags: next.flags | BOLD })
                break
            case 'i':
            case 'em':
            case 'cite':
            case 'dfn':
            case 'var':
                derive({ flags: next.flags | ITALIC })
                break
            case 'x-em':
                derive({ flags: next.flags | BOLD | ITALIC })
                break
            case 'code':
            case 'kbd':
            case 'samp':
            case 'tt':
                if (!ctx.pre) {
                    derive({ flags: next.flags | CODE })
                }
                break
            case 's':
            case 'del':
            case 'strike':
                derive({ flags: next.flags | STRIKE })
                break
            case 'u':
            case 'ins':
                derive({ flags: next.flags | UNDERLINE })
                break
            case 'a':
                derive({ flags: next.flags | LINK })
                break
            case 'small':
            case 'sub':
            case 'sup':
                derive({ flags: next.flags | MUTED })
                break
            case 'mark': {
                const mark = el.getAttribute('risu-mark') ?? ''
                if (mark.endsWith('1')) {
                    derive({ flags: next.flags | QUOTE1 })
                } else if (mark.endsWith('2')) {
                    derive({ flags: next.flags | QUOTE2 })
                }
                break
            }
            case 'img': {
                flush()
                const alt = el.getAttribute('alt')?.trim()
                const block = baseBlock(ctx, 'img')
                block.s.push([alt ? `[${alt}]` : '[image]', MUTED])
                blocks.push(block)
                return
            }
            case 'hr':
                flush()
                blocks.push(baseBlock(ctx, 'hr'))
                return
            case 'h1':
            case 'h2':
            case 'h3':
            case 'h4':
            case 'h5':
            case 'h6':
                flush()
                current = baseBlock(next, 'h')
                current.l = Number(tag[1])
                walkChildren(el, { ...next, flags: next.flags | BOLD })
                flush()
                return
            case 'pre': {
                flush()
                current = baseBlock(next, 'code')
                const lang = el.getAttribute('x-hl-lang')
                if (lang) {
                    current.t = lang
                }
                walkChildren(el, { ...next, pre: true })
                flush()
                return
            }
            case 'blockquote':
                flush()
                walkChildren(el, { ...next, quote: next.quote + 1 })
                flush()
                return
            case 'ul':
            case 'ol': {
                flush()
                const start = Number(el.getAttribute('start') ?? '1')
                walkChildren(el, {
                    ...next,
                    list: {
                        ordered: tag === 'ol',
                        next: Number.isFinite(start) ? start : 1,
                        depth: (ctx.list?.depth ?? 0) + 1,
                    },
                })
                flush()
                return
            }
            case 'li': {
                flush()
                const list = next.list
                const depth = list?.depth ?? 1
                current = baseBlock(next, 'li')
                current.l = depth
                if (list?.ordered) {
                    const value = Number(el.getAttribute('value') ?? list.next)
                    current.m = `${value}.`
                    list.next = value + 1
                } else {
                    current.m = '•'
                }
                walkChildren(el, { ...next, inItem: depth })
                flush()
                return
            }
            case 'tr':
                flush()
                walkChildren(el, next)
                flush()
                return
            case 'td':
            case 'th': {
                if (current && current.s.some((span) => span[0].trim() !== '')) {
                    pushRun(next, ' │ ', MUTED)
                }
                walkChildren(el, tag === 'th' ? { ...next, flags: next.flags | BOLD } : next)
                return
            }
            case 'details': {
                flush()
                const id = ++foldCounter
                const summary = Array.from(el.children).find((child) => child.localName === 'summary')
                const sum = baseBlock(next, 'sum')
                sum.id = id
                if (el.hasAttribute('open')) {
                    sum.o = 1
                }
                current = sum
                if (summary) {
                    walkChildren(summary, next)
                }
                if (!sum.s.some((span) => span[0].trim() !== '')) {
                    sum.s = [['Details', 0]]
                }
                flush()
                const inner: WalkContext = { ...next, folds: [...next.folds, id] }
                for (let child = el.firstChild; child; child = child.nextSibling) {
                    if (child !== summary) {
                        walk(child, inner)
                    }
                }
                flush()
                return
            }
            case 'summary':
                // Only reached for a stray summary outside <details>.
                break
        }

        if (BLOCK_TAGS.has(tag)) {
            flush()
            walkChildren(el, next)
            flush()
            return
        }
        walkChildren(el, next)
    }

    walkChildren(doc.body, {
        flags: 0,
        color: '',
        pre: false,
        quote: 0,
        list: null,
        inItem: 0,
        folds: [],
    })
    flush()
    return blocks
}

export function plainBlocks(text: string): Block[] {
    return text
        .split(/\n{2,}/)
        .map((part) => part.trim())
        .filter((part) => part.length > 0)
        .map((part) => ({ k: 'p', s: [[part, 0]] }) as Block)
}
