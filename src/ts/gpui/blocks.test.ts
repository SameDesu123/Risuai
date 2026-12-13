// @vitest-environment jsdom
import { describe, expect, it } from 'vitest'
import { BOLD, CODE, ITALIC, MUTED, QUOTE1, QUOTE2, htmlToBlocks, plainBlocks } from './blocks'

describe('htmlToBlocks', () => {
    it('keeps paragraphs and inline styles', () => {
        const blocks = htmlToBlocks('<p>Hello <strong>bold</strong> and <em>soft</em> <code>x</code></p><p>Second</p>')
        expect(blocks).toEqual([
            {
                k: 'p',
                s: [
                    ['Hello ', 0],
                    ['bold', BOLD],
                    [' and ', 0],
                    ['soft', ITALIC],
                    [' ', 0],
                    ['x', CODE],
                ],
            },
            { k: 'p', s: [['Second', 0]] },
        ])
    })

    it('turns <br> into line breaks and drops the spaces after them', () => {
        const blocks = htmlToBlocks('<p>one<br>\n   two</p>')
        expect(blocks).toEqual([{ k: 'p', s: [['one\ntwo', 0]] }])
    })

    it('colors Risuai quote marks', () => {
        const blocks = htmlToBlocks('<p>She said <mark risu-mark="quote2">"hi"</mark> and <mark risu-mark="quote1">\'yo\'</mark></p>')
        expect(blocks[0].s).toContainEqual(['"hi"', QUOTE2])
        expect(blocks[0].s).toContainEqual(["'yo'", QUOTE1])
    })

    it('handles headings, lists, quotes, rules and code', () => {
        const blocks = htmlToBlocks(
            '<h2>Title</h2><ul><li>a</li><li>b<ol start="3"><li>c</li></ol></li></ul>' +
                '<blockquote><p>q</p></blockquote><hr><pre x-hl-lang="js"><code>let a = 1\n  b()\n</code></pre>',
        )
        expect(blocks).toEqual([
            { k: 'h', l: 2, s: [['Title', BOLD]] },
            { k: 'li', l: 1, m: '•', s: [['a', 0]] },
            { k: 'li', l: 1, m: '•', s: [['b', 0]] },
            { k: 'li', l: 2, m: '3.', s: [['c', 0]] },
            { k: 'p', q: 1, s: [['q', 0]] },
            { k: 'hr', s: [] },
            { k: 'code', t: 'js', s: [['let a = 1\n  b()', 0]] },
        ])
    })

    it('folds <details> content under its summary', () => {
        const blocks = htmlToBlocks('<details><summary>Thinking</summary><p>secret</p></details><p>after</p>')
        expect(blocks).toEqual([
            { k: 'sum', id: 1, s: [['Thinking', 0]] },
            { k: 'p', f: [1], s: [['secret', 0]] },
            { k: 'p', s: [['after', 0]] },
        ])
    })

    it('skips scripts, styles, buttons and hidden elements, and replaces images', () => {
        const blocks = htmlToBlocks(
            '<style>p{}</style><p>a<button>x</button><span style="display:none">hidden</span></p><img alt="cat"><script>1</script>',
        )
        expect(blocks).toEqual([
            { k: 'p', s: [['a', 0]] },
            { k: 'img', s: [['[cat]', MUTED]] },
        ])
    })

    it('joins table cells with a separator', () => {
        const blocks = htmlToBlocks('<table><tr><th>A</th><th>B</th></tr><tr><td>1</td><td>2</td></tr></table>')
        expect(blocks).toEqual([
            { k: 'p', s: [['A', BOLD], [' │ ', MUTED], ['B', BOLD]] },
            { k: 'p', s: [['1', 0], [' │ ', MUTED], ['2', 0]] },
        ])
    })
})

describe('plainBlocks', () => {
    it('splits on blank lines', () => {
        expect(plainBlocks('a\n\n\nb\nc')).toEqual([
            { k: 'p', s: [['a', 0]] },
            { k: 'p', s: [['b\nc', 0]] },
        ])
    })
})
