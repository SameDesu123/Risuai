import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

vi.mock('src/lang', () => ({
    language: {}
}))

vi.mock('../alert', () => ({
    alertError: vi.fn(),
    alertInput: vi.fn(),
    waitAlert: vi.fn()
}))

vi.mock('../util', () => ({
    base64url: vi.fn(),
    getKeypairStore: vi.fn(),
    saveKeypairStore: vi.fn()
}))

import { NodeStorage, getRateLimitWaitMs } from './nodeStorage'

describe('NodeStorage.setItem', () => {
    const fetchMock = vi.fn()
    let storage:NodeStorage

    beforeEach(() => {
        fetchMock.mockReset()
        vi.stubGlobal('fetch', fetchMock)
        storage = new NodeStorage()
        vi.spyOn(storage as any, 'checkAuth').mockResolvedValue(undefined)
        vi.spyOn(storage, 'createAuth').mockResolvedValue('test-auth')
    })

    afterEach(() => {
        vi.unstubAllGlobals()
        vi.restoreAllMocks()
    })

    it('includes storage context and JSON server details for HTTP errors', async () => {
        fetchMock.mockResolvedValue(new Response(JSON.stringify({
            error: 'Failed to write storage item',
            code: 'ENOSPC',
            message: "ENOSPC: no space left on device, open './save/64617461626173652f64617461626173652e62696e'"
        }), {
            status: 507,
            statusText: 'Insufficient Storage',
            headers: {
                'content-type': 'application/json'
            }
        }))

        await expect(storage.setItem('database/database.bin', new Uint8Array(2048))).rejects.toThrow(
            'Node storage setItem failed.\n' +
            'Key: database/database.bin\n' +
            'Size: 2048 bytes (2.00 KiB)\n' +
            'HTTP: 507 Insufficient Storage\n' +
            'Server: Failed to write storage item | ENOSPC | ' +
            "ENOSPC: no space left on device, open './save/64617461626173652f64617461626173652e62696e'"
        )
    })

    it('includes structured server details for payload limit errors', async () => {
        fetchMock.mockResolvedValue(new Response(JSON.stringify({
            error: 'Storage payload is too large',
            code: 'PAYLOAD_TOO_LARGE',
            message: 'Storage writes are limited to 100 MiB.'
        }), {
            status: 413,
            statusText: 'Payload Too Large',
            headers: {
                'content-type': 'application/json'
            }
        }))

        await expect(storage.setItem('assets/example', new Uint8Array(3))).rejects.toThrow(
            'HTTP: 413 Payload Too Large\n' +
            'Server: Storage payload is too large | PAYLOAD_TOO_LARGE | Storage writes are limited to 100 MiB.'
        )
    })

    it('extracts useful text from an HTML error response', async () => {
        fetchMock.mockResolvedValue(new Response(
            '<!DOCTYPE html><html><body><pre>PayloadTooLargeError: request entity too large<br>at parser</pre></body></html>',
            {
                status: 413,
                statusText: 'Payload Too Large',
                headers: {
                    'content-type': 'text/html'
                }
            }
        ))

        await expect(storage.setItem('assets/example', new Uint8Array(3))).rejects.toThrow(
            'HTTP: 413 Payload Too Large\nServer: PayloadTooLargeError: request entity too large\nat parser'
        )
    })

    it('distinguishes network failures from HTTP failures', async () => {
        fetchMock.mockRejectedValue(new TypeError('Failed to fetch'))

        await expect(storage.setItem('database/database.bin', new Uint8Array(3))).rejects.toThrow(
            'Node storage setItem request failed.\n' +
            'Key: database/database.bin\n' +
            'Size: 3 bytes\n' +
            'Cause: Failed to fetch'
        )
    })
})

describe('NodeStorage rate limit retries', () => {
    const fetchMock = vi.fn()
    let storage:NodeStorage

    beforeEach(() => {
        fetchMock.mockReset()
        vi.stubGlobal('fetch', fetchMock)
        vi.useFakeTimers()
        vi.spyOn(console, 'warn').mockImplementation(() => {})
        storage = new NodeStorage()
        vi.spyOn(storage as any, 'checkAuth').mockResolvedValue(undefined)
        vi.spyOn(storage, 'createAuth').mockResolvedValue('test-auth')
    })

    afterEach(() => {
        vi.useRealTimers()
        vi.unstubAllGlobals()
        vi.restoreAllMocks()
    })

    const rateLimited = (headers:Record<string, string> = {}) => new Response(JSON.stringify({ error: 'Too many requests.' }), {
        status: 429,
        headers
    })

    it('waits as long as a 429 response says and reads again', async () => {
        fetchMock
            .mockResolvedValueOnce(rateLimited({ 'retry-after': '2' }))
            .mockResolvedValueOnce(new Response(new Uint8Array([1, 2, 3])))
        const result = storage.getItem('remotes/a.local.bin')
        await vi.advanceTimersByTimeAsync(1999)
        expect(fetchMock).toHaveBeenCalledTimes(1)
        await vi.advanceTimersByTimeAsync(1)
        expect([...await result]).toEqual([1, 2, 3])
        expect(fetchMock).toHaveBeenCalledTimes(2)
    })

    it('gives up after three retries', async () => {
        fetchMock.mockImplementation(async () => rateLimited())
        const result = expect(storage.getItem('remotes/a.local.bin')).rejects.toBe('getItem Error')
        await vi.advanceTimersByTimeAsync(3 * 5000)
        await result
        expect(fetchMock).toHaveBeenCalledTimes(4)
    })

    it('does not retry other errors', async () => {
        fetchMock.mockResolvedValue(new Response('', { status: 500 }))
        await expect(storage.getItem('remotes/a.local.bin')).rejects.toBe('getItem Error')
        expect(fetchMock).toHaveBeenCalledTimes(1)
    })

    it('waits out a 429 for writes, listing and removal too', async () => {
        fetchMock
            .mockResolvedValueOnce(rateLimited({ 'retry-after': '1' }))
            .mockResolvedValueOnce(Response.json({ success: true }))
            .mockResolvedValueOnce(rateLimited({ 'retry-after': '1' }))
            .mockResolvedValueOnce(Response.json({ success: true, content: ['remotes/a.local.bin'] }))
            .mockResolvedValueOnce(rateLimited({ 'retry-after': '1' }))
            .mockResolvedValueOnce(Response.json({ success: true }))

        const write = storage.setItem('remotes/a.local.bin', new Uint8Array([1]))
        await vi.advanceTimersByTimeAsync(1000)
        await write
        const keys = storage.keys()
        await vi.advanceTimersByTimeAsync(1000)
        expect(await keys).toEqual(['remotes/a.local.bin'])
        const remove = storage.removeItem('remotes/a.local.bin')
        await vi.advanceTimersByTimeAsync(1000)
        await remove

        expect(fetchMock.mock.calls.map(([url]) => url)).toEqual([
            '/api/write', '/api/write', '/api/list', '/api/list', '/api/remove', '/api/remove'
        ])
    })

    it('reads the wait from Retry-After, then RateLimit-Reset, within bounds', () => {
        const now = Date.parse('2026-12-03T00:00:00Z')
        expect(getRateLimitWaitMs(rateLimited({ 'retry-after': '3' }), now)).toBe(3000)
        expect(getRateLimitWaitMs(rateLimited({ 'retry-after': 'Thu, 03 Dec 2026 00:00:07 GMT' }), now)).toBe(7000)
        expect(getRateLimitWaitMs(rateLimited({ 'ratelimit-reset': '10' }), now)).toBe(10000)
        expect(getRateLimitWaitMs(rateLimited(), now)).toBe(5000)
        expect(getRateLimitWaitMs(rateLimited({ 'retry-after': '0' }), now)).toBe(500)
        expect(getRateLimitWaitMs(rateLimited({ 'retry-after': '600' }), now)).toBe(60000)
    })
})
