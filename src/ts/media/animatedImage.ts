import { getImageType } from './imageType'

function readAscii(data: Uint8Array, offset: number, length: number) {
    return String.fromCharCode(...data.subarray(offset, offset + length))
}

function isAnimatedPng(data: Uint8Array) {
    const view = new DataView(data.buffer, data.byteOffset, data.byteLength)
    // an animated PNG declares itself with an acTL chunk before the first IDAT chunk
    let offset = 8
    while (offset + 8 <= data.length) {
        const type = readAscii(data, offset + 4, 4)
        if (type === 'acTL') {
            return true
        }
        if (type === 'IDAT') {
            return false
        }
        offset += 12 + view.getUint32(offset)
    }
    return false
}

/**
 * Whether an image can move, so that drawing it to a canvas would freeze it.
 * Every GIF counts, since telling a still one apart needs a walk through all its blocks.
 */
export function mayBeAnimated(data: Uint8Array): boolean {
    switch (getImageType(data)) {
        case 'GIF':
            return true
        case 'PNG':
            return isAnimatedPng(data)
        case 'WEBP':
            // the animation bit of the extended format header
            return readAscii(data, 12, 4) === 'VP8X' && (data[20] & 0x02) !== 0
        default:
            // animated AVIF has its own brand, which getImageType does not know
            return readAscii(data, 4, 8) === 'ftypavis'
    }
}
