import { describe, expect, test } from 'vitest'
import { mayBeAnimated } from '../animatedImage'

const ascii = (text: string) => [...text].map((c) => c.charCodeAt(0))
const pngChunk = (type: string, length = 4) => [0, 0, 0, length, ...ascii(type), ...new Array(length + 4).fill(0)]
const png = (...chunks: number[][]) => new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, ...chunks.flat()])
const webp = (chunk: string, flags: number) =>
    new Uint8Array([...ascii('RIFF'), 0, 0, 0, 0, ...ascii('WEBP'), ...ascii(chunk), 10, 0, 0, 0, flags, 0, 0, 0])

describe('mayBeAnimated', () => {
    test.each([
        ['a GIF', new Uint8Array(ascii('GIF89a')), true],
        ['an animated PNG', png(pngChunk('IHDR', 13), pngChunk('acTL', 8), pngChunk('IDAT')), true],
        ['a still PNG', png(pngChunk('IHDR', 13), pngChunk('IDAT'), pngChunk('acTL', 8)), false],
        ['a cut off PNG', png([0, 0, 0]), false],
        ['an animated WebP', webp('VP8X', 0x12), true],
        ['a still extended WebP', webp('VP8X', 0x10), false],
        ['a plain WebP', webp('VP8 ', 0x02), false],
        ['an animated AVIF', new Uint8Array([0, 0, 0, 32, ...ascii('ftypavis')]), true],
        ['a still AVIF', new Uint8Array([0, 0, 0, 32, ...ascii('ftypavif')]), false],
        ['an empty file', new Uint8Array(), false],
    ])('%s', (_name, data, expected) => {
        expect(mayBeAnimated(data)).toBe(expected)
    })
})
