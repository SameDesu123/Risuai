import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { flushSync, mount, tick, unmount } from 'svelte'
import SidebarAvatar from './SidebarAvatar.svelte'

vi.mock('src/ts/gui/tooltip', () => ({ tooltipRight: () => {} }))

type AvatarProps = {
    rounded: boolean
    name: string
    chaId: string
    srcKey: string
    src: () => Promise<string>
    onVisible: () => void
    onError: () => void
}

function deferred() {
    let resolve: (value: string) => void = () => {}
    const promise = new Promise<string>((r) => { resolve = r })
    return { promise, resolve }
}

const settle = async () => {
    await new Promise((resolve) => setTimeout(resolve))
    await tick()
}

let app: Record<string, unknown> | undefined
const shown = () => document.querySelector<HTMLImageElement>('img.sidebar-avatar-image')

function mountAvatar(overrides: Partial<AvatarProps> = {}) {
    const props: AvatarProps = $state({
        rounded: false,
        name: 'Alice',
        chaId: 'a',
        srcKey: 'a:original',
        src: async () => '/original.png',
        onVisible: vi.fn(),
        onError: vi.fn(),
        ...overrides,
    })
    app = mount(SidebarAvatar, { target: document.body, props })
    flushSync()
    return props
}

beforeEach(() => {
    vi.stubGlobal('IntersectionObserver', undefined)
})

afterEach(async () => {
    if (app) {
        await unmount(app)
    }
    app = undefined
    vi.unstubAllGlobals()
})

describe('SidebarAvatar', () => {
    it('keeps the image on screen until its replacement is ready', async () => {
        const props = mountAvatar()
        await settle()
        const image = shown()
        expect(image?.getAttribute('src')).toBe('/original.png')

        const thumbnail = deferred()
        props.src = () => thumbnail.promise
        props.srcKey = 'a:thumbnail'
        await settle()
        expect(shown()).toBe(image)
        expect(image?.getAttribute('src')).toBe('/original.png')

        thumbnail.resolve('/thumbnail.png')
        await settle()
        expect(shown()).toBe(image)
        expect(image?.getAttribute('src')).toBe('/thumbnail.png')
    })

    it('does not show the previous character once it is reused for another', async () => {
        const props = mountAvatar()
        await settle()

        const other = deferred()
        props.src = () => other.promise
        props.srcKey = 'b:original'
        props.chaId = 'b'
        await settle()
        expect(shown()).toBeNull()
        expect(props.onVisible).toHaveBeenCalledTimes(2)

        other.resolve('/other.png')
        await settle()
        expect(shown()?.getAttribute('src')).toBe('/other.png')
    })

    it('ignores a slow answer that was overtaken by a newer one', async () => {
        const slow = deferred()
        const props = mountAvatar({ src: () => slow.promise })
        props.src = async () => '/thumbnail.png'
        props.srcKey = 'a:thumbnail'
        await settle()
        slow.resolve('/original.png')
        await settle()

        expect(shown()?.getAttribute('src')).toBe('/thumbnail.png')
    })

    it('reports a failed image only while it is the current one', async () => {
        const props = mountAvatar()
        await settle()
        shown()?.dispatchEvent(new Event('error'))
        expect(props.onError).toHaveBeenCalledTimes(1)

        props.src = () => new Promise(() => {})
        props.srcKey = 'a:thumbnail'
        await settle()
        shown()?.dispatchEvent(new Event('error'))
        expect(props.onError).toHaveBeenCalledTimes(1)
    })
})
