import { beforeEach, describe, expect, test, vi } from 'vitest'

const mocks = vi.hoisted(() => ({
    saveImage: vi.fn(),
    readImage: vi.fn(),
    getFileSrc: vi.fn(),
    markCharactersForSave: vi.fn(),
    forageStorage: { isAccount: false },
    hasher: vi.fn(),
    findCharacterbyId: vi.fn(),
    alertStoreSet: vi.fn(),
    alertError: vi.fn(),
    selectSingleFile: vi.fn(),
    getColdStorageItem: vi.fn(),
    selectedCharIDValue: -1,
    dbState: {
        db: {
            hideAllImages: false,
            characters: [],
        } as any,
    },
}))

vi.mock('./storage/database.svelte', () => ({
    saveImage: (...args: any[]) => mocks.saveImage(...args),
    defaultSdDataFunc: vi.fn(),
    getDatabase: vi.fn(() => mocks.dbState.db),
    getCharacterByIndex: vi.fn(),
    setCharacterByIndex: vi.fn(),
}))

vi.mock('./stores.svelte', () => ({
    DBState: mocks.dbState,
    MobileGUIStack: { set: vi.fn() },
    OpenRealmStore: { set: vi.fn() },
    selectedCharID: {
        set: vi.fn((value: number) => {
            mocks.selectedCharIDValue = value
        }),
        subscribe: vi.fn((run: (value: number) => void) => {
            run(mocks.selectedCharIDValue)
            return () => {}
        }),
    },
}))

vi.mock('./globalApi.svelte', () => ({
    AppendableBuffer: class AppendableBuffer {},
    changeChatTo: vi.fn(),
    checkCharOrder: vi.fn(),
    downloadFile: vi.fn(),
    forageStorage: mocks.forageStorage,
    getFileSrc: (...args: any[]) => mocks.getFileSrc(...args),
    markCharactersForSave: (chaIds: Iterable<string>) => mocks.markCharactersForSave([...chaIds]),
    readImage: (...args: any[]) => mocks.readImage(...args),
    requiresFullEncoderReload: { state: false },
}))

vi.mock('./util', () => ({
    asBuffer: (arr: Uint8Array) => arr,
    checkNullish: (data: any) => data === undefined || data === null,
    findCharacterbyId: (...args: any[]) => mocks.findCharacterbyId(...args),
    getUserName: vi.fn(),
    selectMultipleFile: vi.fn(),
    selectSingleFile: (...args: any[]) => mocks.selectSingleFile(...args),
}))

vi.mock('./parser/parser.svelte', () => ({
    hasher: (...args: any[]) => mocks.hasher(...args),
    parseMarkdownSafe: (value: string) => value,
}))

vi.mock('./alert', () => ({
    alertAddCharacter: vi.fn(),
    alertConfirm: vi.fn(),
    alertError: (...args: any[]) => mocks.alertError(...args),
    alertNormal: vi.fn(),
    alertSelect: vi.fn(),
    alertStore: { set: (...args: any[]) => mocks.alertStoreSet(...args) },
    alertWait: vi.fn(),
}))

vi.mock('../lang', () => ({ language: {} }))
vi.mock('./media', async () => ({
    getImageType: vi.fn(() => 'PNG'),
    mayBeAnimated: (await vi.importActual<typeof import('./media/animatedImage')>('./media/animatedImage')).mayBeAnimated,
}))
vi.mock('./process/inlayScreen', () => ({ updateInlayScreen: vi.fn() }))
vi.mock('./translator/translator', () => ({ translateHTML: vi.fn() }))
vi.mock('./process/index.svelte', () => ({
    doingChat: {
        subscribe: (run: (value: boolean) => void) => {
            run(false)
            return () => {}
        },
    },
}))
vi.mock('./characterCards', () => ({ importCharacter: vi.fn() }))
vi.mock('./pngChunk', () => ({
    PngChunk: {
        readGenerator: vi.fn(() => ({
            async *[Symbol.asyncIterator]() {},
        })),
    },
}))
vi.mock('./process/coldstorage.svelte', () => ({ getColdStorageItem: (...args: any[]) => mocks.getColdStorageItem(...args) }))

import {
    changeChar,
    clearCharacterImageThumbnail,
    ensureCharacterSidebarImageThumbnail,
    generateMissingImageThumbnails,
    getCharacterSidebarImage,
    makeGroupImage,
    markCharacterImageThumbnailFailed,
    requestVisibleImageThumbnail,
    selectCharImg,
} from './characters'
import { DBState } from './stores.svelte'

const originalCreateElement = document.createElement.bind(document)
let mockCanvas: any

function createDeferred<T>() {
    let resolve: (value: T) => void = () => {}
    const promise = new Promise<T>((resolvePromise) => {
        resolve = resolvePromise
    })
    return { promise, resolve }
}

function installImageAndCanvasMocks(blob: Blob | null = new Blob([new Uint8Array([9, 8, 7])], { type: 'image/webp' })) {
    vi.stubGlobal(
        'Image',
        class {
            width = 320
            height = 180
            onload: (() => void) | null = null
            onerror: (() => void) | null = null

            set src(_value: string) {
                queueMicrotask(() => this.onload?.())
            }
        },
    )

    vi.stubGlobal('createImageBitmap', vi.fn(async () => ({ width: 320, height: 180, close: vi.fn() })))

    vi.spyOn(document, 'createElement').mockImplementation((tagName: string) => {
        if (tagName !== 'canvas') {
            return originalCreateElement(tagName)
        }

        mockCanvas = {
            width: 0,
            height: 0,
            getContext: vi.fn(() => ({
                drawImage: vi.fn(),
            })),
            toBlob: vi.fn((callback: (blob: Blob | null) => void) => {
                callback(blob)
            }),
            toDataURL: vi.fn(() => 'data:image/png;base64,AQID'),
            remove: vi.fn(),
        }
        return mockCanvas
    })
}

beforeEach(() => {
    vi.restoreAllMocks()
    vi.clearAllMocks()
    mocks.dbState.db = {
        hideAllImages: false,
        characters: [],
    }
    mocks.getFileSrc.mockImplementation(async (loc: string) => `resolved:${loc}`)
    mocks.forageStorage.isAccount = false
    mocks.hasher.mockResolvedValue('thumbhash')
    mocks.saveImage.mockImplementation(async (_data: Uint8Array, customId = '', fileName = '') => {
        if(!customId){
            return 'assets/generated-group.png'
        }
        const ext = fileName.split('.').pop() ?? 'png'
        return `assets/${customId}.${ext}`
    })
    mocks.findCharacterbyId.mockImplementation((id: string) => ({ image: `assets/${id}.png` }))
    mocks.alertStoreSet.mockClear()
    mocks.selectedCharIDValue = -1
    mockCanvas = undefined
})

describe('getCharacterSidebarImage', () => {
    test('uses an existing thumbnail before the original icon', async () => {
        ;(DBState.db as any).characters = [{
            chaId: 'char-1',
            image: 'assets/full.png',
            imageThumbnail: 'assets/existing.webp',
            imageThumbnailVersion: 3,
            imageThumbnailSource: 'assets/full.png',
        }]

        await expect(getCharacterSidebarImage(0)).resolves.toBe('resolved:assets/existing.webp')

        expect(mocks.getFileSrc).toHaveBeenCalledWith('assets/existing.webp')
        expect(mocks.readImage).not.toHaveBeenCalled()
        expect(mocks.saveImage).not.toHaveBeenCalled()
    })

    test('shows the original icon and drops the thumbnail when its file is missing', async () => {
        mocks.getFileSrc.mockImplementation(async (loc: string) => loc === 'assets/missing.webp' ? '' : `resolved:${loc}`)
        ;(DBState.db as any).characters = [{
            chaId: 'char-1',
            image: 'assets/missing-thumbnail.png',
            imageThumbnail: 'assets/missing.webp',
            imageThumbnailVersion: 3,
            imageThumbnailSource: 'assets/missing-thumbnail.png',
        }]

        await expect(getCharacterSidebarImage(0)).resolves.toBe('resolved:assets/missing-thumbnail.png')

        // saved as cleared, so the next launch makes it again
        expect(DBState.db.characters[0].imageThumbnail).toBe('')
        expect(mocks.markCharactersForSave).toHaveBeenCalledWith(['char-1'])

        // but not within this session, where it could loop
        await expect(ensureCharacterSidebarImageThumbnail(0)).resolves.toBe('')
        expect(mocks.readImage).not.toHaveBeenCalled()
    })

    test('falls back to the original icon without mutating a stale thumbnail', async () => {
        ;(DBState.db as any).characters = [{
            chaId: 'char-1',
            image: 'assets/full.png',
            imageThumbnail: 'assets/old.webp',
        }]

        await expect(getCharacterSidebarImage(0)).resolves.toBe('resolved:assets/full.png')

        expect(mocks.getFileSrc).not.toHaveBeenCalledWith('assets/old.webp')
        expect(mocks.readImage).not.toHaveBeenCalled()
        expect(mocks.saveImage).not.toHaveBeenCalled()
        expect(DBState.db.characters[0].imageThumbnail).toBe('assets/old.webp')
        expect(DBState.db.characters[0].imageThumbnailVersion).toBeUndefined()
    })

    test('does not use a thumbnail created for a different source image', async () => {
        ;(DBState.db as any).characters = [{
            chaId: 'char-1',
            image: 'assets/new.png',
            imageThumbnail: 'assets/old.webp',
            imageThumbnailVersion: 3,
            imageThumbnailSource: 'assets/old.png',
        }]

        await expect(getCharacterSidebarImage(0)).resolves.toBe('resolved:assets/new.png')

        expect(mocks.getFileSrc).not.toHaveBeenCalledWith('assets/old.webp')
    })

    test('falls back to the original icon when no thumbnail is cached', async () => {
        ;(DBState.db as any).characters = [{
            chaId: 'char-1',
            image: 'assets/full.png',
        }]

        await expect(getCharacterSidebarImage(0)).resolves.toBe('resolved:assets/full.png')

        expect(mocks.readImage).not.toHaveBeenCalled()
        expect(mocks.saveImage).not.toHaveBeenCalled()
        expect(DBState.db.characters[0].imageThumbnail).toBeUndefined()
    })

    test('does not create thumbnails while all images are hidden', async () => {
        ;(DBState.db as any).hideAllImages = true
        ;(DBState.db as any).characters = [{
            chaId: 'char-1',
            image: 'assets/full.png',
        }]

        await expect(getCharacterSidebarImage(0)).resolves.toBe('/none.webp')

        expect(mocks.readImage).not.toHaveBeenCalled()
        expect(mocks.saveImage).not.toHaveBeenCalled()
        expect(DBState.db.characters[0].imageThumbnail).toBeUndefined()
    })
})

describe('ensureCharacterSidebarImageThumbnail', () => {
    test('creates a low-res thumbnail under assets when missing', async () => {
        installImageAndCanvasMocks()
        mocks.readImage.mockResolvedValue(new Uint8Array([1, 2, 3]))
        ;(DBState.db as any).characters = [{
            chaId: 'char-1',
            image: 'assets/full.png',
        }]

        await expect(ensureCharacterSidebarImageThumbnail(0)).resolves.toBe('assets/thumbhash.png')

        expect(mocks.markCharactersForSave).toHaveBeenCalledWith(['char-1'])
        expect(mocks.readImage).toHaveBeenCalledWith('assets/full.png')
        expect(mockCanvas.width).toBe(192)
        expect(mockCanvas.height).toBe(108)
        expect(mockCanvas.toBlob).toHaveBeenCalledWith(expect.any(Function), 'image/webp', 0.8)
        expect(mocks.saveImage).toHaveBeenCalledWith(expect.any(Uint8Array), 'thumbhash', 'thumbnail.png')
        expect(DBState.db.characters[0].imageThumbnail).toBe('assets/thumbhash.png')
        expect(DBState.db.characters[0].imageThumbnailVersion).toBe(3)
        expect(DBState.db.characters[0].imageThumbnailSource).toBe('assets/full.png')
    })

    test('keeps a current thumbnail without reading the original icon', async () => {
        ;(DBState.db as any).characters = [{
            chaId: 'char-1',
            image: 'assets/full.png',
            imageThumbnail: 'assets/existing.webp',
            imageThumbnailVersion: 3,
            imageThumbnailSource: 'assets/full.png',
        }]

        await expect(ensureCharacterSidebarImageThumbnail(0)).resolves.toBe('assets/existing.webp')

        expect(mocks.readImage).not.toHaveBeenCalled()
        expect(mocks.markCharactersForSave).not.toHaveBeenCalled()
    })

    test('regenerates stale thumbnails from an older thumbnail version', async () => {
        installImageAndCanvasMocks()
        mocks.readImage.mockResolvedValue(new Uint8Array([1, 2, 3]))
        ;(DBState.db as any).characters = [{
            chaId: 'char-1',
            image: 'assets/full.png',
            imageThumbnail: 'assets/old.webp',
        }]

        await expect(ensureCharacterSidebarImageThumbnail(0)).resolves.toBe('assets/thumbhash.png')

        expect(mocks.getFileSrc).not.toHaveBeenCalledWith('assets/old.webp')
        expect(mocks.readImage).toHaveBeenCalledWith('assets/full.png')
        expect(DBState.db.characters[0].imageThumbnail).toBe('assets/thumbhash.png')
        expect(DBState.db.characters[0].imageThumbnailVersion).toBe(3)
        expect(DBState.db.characters[0].imageThumbnailSource).toBe('assets/full.png')
    })

    test('regenerates a thumbnail whose recorded source no longer matches', async () => {
        installImageAndCanvasMocks()
        mocks.readImage.mockResolvedValue(new Uint8Array([1, 2, 3]))
        ;(DBState.db as any).characters = [{
            chaId: 'char-1',
            image: 'assets/new.png',
            imageThumbnail: 'assets/old.webp',
            imageThumbnailVersion: 3,
            imageThumbnailSource: 'assets/old.png',
        }]

        await expect(ensureCharacterSidebarImageThumbnail(0)).resolves.toBe('assets/thumbhash.png')

        expect(mocks.readImage).toHaveBeenCalledWith('assets/new.png')
        expect(DBState.db.characters[0].imageThumbnailSource).toBe('assets/new.png')
    })

    test('does not attach an in-flight thumbnail after the source image changes', async () => {
        installImageAndCanvasMocks()
        const thumbnailSave = createDeferred<string>()
        mocks.readImage.mockResolvedValue(new Uint8Array([1, 2, 3]))
        mocks.saveImage.mockReturnValue(thumbnailSave.promise)
        ;(DBState.db as any).characters = [{
            chaId: 'char-1',
            image: 'assets/old.png',
        }]

        const pending = ensureCharacterSidebarImageThumbnail(0)
        await vi.waitFor(() => expect(mocks.saveImage).toHaveBeenCalled())
        DBState.db.characters[0].image = 'assets/new.png'
        thumbnailSave.resolve('assets/old.webp')

        await expect(pending).resolves.toBe('')
        expect(DBState.db.characters[0].imageThumbnail).toBeUndefined()
        expect(DBState.db.characters[0].imageThumbnailSource).toBeUndefined()
    })

    test('does not create thumbnails while all images are hidden', async () => {
        ;(DBState.db as any).hideAllImages = true
        ;(DBState.db as any).characters = [{
            chaId: 'char-1',
            image: 'assets/full.png',
        }]

        await expect(ensureCharacterSidebarImageThumbnail(0)).resolves.toBe('')

        expect(mocks.readImage).not.toHaveBeenCalled()
        expect(mocks.saveImage).not.toHaveBeenCalled()
        expect(DBState.db.characters[0].imageThumbnail).toBeUndefined()
    })

    test('leaves the thumbnail empty if generation fails', async () => {
        vi.spyOn(console, 'error').mockImplementation(() => {})
        mocks.readImage.mockRejectedValue(new Error('missing image'))
        ;(DBState.db as any).characters = [{
            chaId: 'char-1',
            image: 'assets/full.png',
        }]

        await expect(ensureCharacterSidebarImageThumbnail(0)).resolves.toBe('')

        expect(mocks.saveImage).not.toHaveBeenCalled()
        expect(DBState.db.characters[0].imageThumbnail).toBeUndefined()
    })
})

describe('animated icons', () => {
    const gif = new Uint8Array([0x47, 0x49, 0x46, 0x38, 0x39, 0x61, 0, 0])

    beforeEach(() => {
        installImageAndCanvasMocks()
        mocks.readImage.mockResolvedValue(gif)
        ;(DBState.db as any).characters = [{ chaId: 'char-1', image: 'assets/moving.gif' }]
    })

    test('keeps showing the original, since a thumbnail would freeze it', async () => {
        await expect(ensureCharacterSidebarImageThumbnail(0)).resolves.toBe('')

        expect(mocks.saveImage).not.toHaveBeenCalled()
        await expect(getCharacterSidebarImage(0)).resolves.toBe('resolved:assets/moving.gif')
    })

    test('remembers the decision instead of reading the icon again', async () => {
        await ensureCharacterSidebarImageThumbnail(0)
        expect(mocks.markCharactersForSave).toHaveBeenCalledWith(['char-1'])

        await ensureCharacterSidebarImageThumbnail(0)
        generateMissingImageThumbnails()
        await new Promise((resolve) => setTimeout(resolve, 80))
        expect(mocks.readImage).toHaveBeenCalledTimes(1)
    })

    test('makes a thumbnail once a still icon is chosen', async () => {
        await ensureCharacterSidebarImageThumbnail(0)
        DBState.db.characters[0].image = 'assets/still.png'
        mocks.readImage.mockResolvedValue(new Uint8Array([1, 2, 3]))

        await expect(ensureCharacterSidebarImageThumbnail(0)).resolves.toBe('assets/thumbhash.png')
    })
})

describe('changeChar', () => {
    const settled = { imageThumbnail: 'assets/thumb.png', imageThumbnailVersion: 3, imageThumbnailSource: 'assets/icon.png' }

    test('keeps the thumbnail made while the character was in cold storage', async () => {
        ;(DBState.db as any).characters = [{ chaId: 'char-1', image: 'assets/icon.png', coldstorage: 'cold-1', ...settled }]
        mocks.getColdStorageItem.mockResolvedValue({ character: { chaId: 'char-1', image: 'assets/icon.png', chats: [] } })

        await changeChar(0).catch(() => {}) // the rest of the opening is not mocked

        expect(DBState.db.characters[0].coldstorage).toBeUndefined()
        expect(DBState.db.characters[0]).toMatchObject(settled)
    })
})

describe('thumbnail queue', () => {
    const icons = (count: number) => Array.from({ length: count }, (_, i) => ({
        chaId: `char-${i}`,
        image: `assets/icon-${i}.png`,
    }))
    const readOrder = () => mocks.readImage.mock.calls.map(([loc]) => loc)
    const allThumbnailsMade = () => DBState.db.characters.every((c) => c.imageThumbnail)

    beforeEach(() => {
        installImageAndCanvasMocks()
        mocks.readImage.mockResolvedValue(new Uint8Array([1, 2, 3]))
    })

    test('makes only the missing thumbnails at boot and saves them together', async () => {
        const characters: any[] = icons(3)
        characters[1] = {
            ...characters[1],
            imageThumbnail: 'assets/existing.webp',
            imageThumbnailVersion: 3,
            imageThumbnailSource: characters[1].image,
        }
        ;(DBState.db as any).characters = [...characters, { chaId: 'no-icon' }]

        generateMissingImageThumbnails()
        await vi.waitFor(() => expect(mocks.markCharactersForSave).toHaveBeenCalled())

        expect(readOrder()).toEqual(['assets/icon-0.png', 'assets/icon-2.png'])
        expect(mocks.markCharactersForSave.mock.calls).toEqual([[['char-0', 'char-2']]])
        expect(DBState.db.characters[1].imageThumbnail).toBe('assets/existing.webp')
    })

    test('waits for the boot cleanup, which would delete thumbnails written meanwhile', async () => {
        vi.resetModules()
        const fresh = await import('./characters')
        ;(DBState.db as any).characters = icons(2)
        mocks.forageStorage.isAccount = true

        fresh.requestVisibleImageThumbnail(1)
        await new Promise((resolve) => setTimeout(resolve, 80))
        expect(mocks.readImage).not.toHaveBeenCalled()

        fresh.generateMissingImageThumbnails()
        await vi.waitFor(() => expect(mocks.markCharactersForSave).toHaveBeenCalledWith(['char-1']))
    })

    test('saves a large library once, not every few icons', async () => {
        ;(DBState.db as any).characters = icons(45)
        vi.stubGlobal('requestIdleCallback', (run: () => void) => queueMicrotask(run))

        generateMissingImageThumbnails()
        await vi.waitFor(() => expect(mocks.markCharactersForSave).toHaveBeenCalled())

        expect(allThumbnailsMade()).toBe(true)
        expect(mocks.markCharactersForSave).toHaveBeenCalledTimes(1)
        vi.stubGlobal('requestIdleCallback', undefined)
    })

    test('saves the progress of a slow run in between', async () => {
        ;(DBState.db as any).characters = icons(3)
        let now = 0
        vi.spyOn(Date, 'now').mockImplementation(() => now)
        mocks.readImage.mockImplementation(async () => {
            now += 20_000
            return new Uint8Array([1, 2, 3])
        })

        generateMissingImageThumbnails()
        await vi.waitFor(() => expect(mocks.markCharactersForSave).toHaveBeenCalledTimes(2))

        expect(mocks.markCharactersForSave.mock.calls).toEqual([[['char-0', 'char-1']], [['char-2']]])
    })

    test('makes visible icons before the rest, the latest request first', async () => {
        ;(DBState.db as any).characters = icons(5)
        const firstRead = createDeferred<Uint8Array>()
        mocks.readImage.mockReturnValueOnce(firstRead.promise)

        generateMissingImageThumbnails()
        await vi.waitFor(() => expect(mocks.readImage).toHaveBeenCalledTimes(1))
        requestVisibleImageThumbnail(3)
        requestVisibleImageThumbnail(4)
        firstRead.resolve(new Uint8Array([1, 2, 3]))
        await vi.waitFor(() => expect(allThumbnailsMade()).toBe(true))

        expect(readOrder()).toEqual([0, 4, 3, 1, 2].map((i) => `assets/icon-${i}.png`))
        await vi.waitFor(() => expect(mocks.markCharactersForSave).toHaveBeenCalled())
    })

    test('continues after an icon that cannot be read', async () => {
        vi.spyOn(console, 'error').mockImplementation(() => {})
        ;(DBState.db as any).characters = icons(2)
        mocks.readImage.mockRejectedValueOnce(new Error('missing image'))

        generateMissingImageThumbnails()
        await vi.waitFor(() => expect(mocks.markCharactersForSave).toHaveBeenCalledWith(['char-1']))

        expect(DBState.db.characters[0].imageThumbnail).toBeUndefined()
    })

    test('makes only visible icons on account storage', async () => {
        mocks.forageStorage.isAccount = true
        ;(DBState.db as any).characters = icons(3)

        generateMissingImageThumbnails()
        requestVisibleImageThumbnail(1)
        await vi.waitFor(() => expect(mocks.markCharactersForSave).toHaveBeenCalledWith(['char-1']))

        expect(readOrder()).toEqual(['assets/icon-1.png'])
    })

    test('does nothing while all images are hidden', async () => {
        ;(DBState.db as any).hideAllImages = true
        ;(DBState.db as any).characters = icons(2)

        generateMissingImageThumbnails()
        requestVisibleImageThumbnail(0)
        await new Promise((resolve) => setTimeout(resolve, 80))

        expect(mocks.readImage).not.toHaveBeenCalled()
    })
})

describe('selectCharImg', () => {
    test('preserves the current icon if saving the replacement fails', async () => {
        mocks.selectSingleFile.mockResolvedValue({
            data: new Uint8Array([1, 2, 3]),
            name: 'new.png',
        })
        mocks.saveImage.mockRejectedValueOnce(new Error('storage full'))
        ;(DBState.db as any).characters = [{
            type: 'character',
            chaId: 'char-1',
            image: 'assets/old.png',
            imageThumbnail: 'assets/old.webp',
            imageThumbnailVersion: 3,
            imageThumbnailSource: 'assets/old.png',
            ccAssets: [],
        }]

        await expect(selectCharImg(0)).rejects.toThrow('storage full')

        expect(DBState.db.characters[0].image).toBe('assets/old.png')
        expect(DBState.db.characters[0].imageThumbnail).toBe('assets/old.webp')
        expect((DBState.db.characters[0] as any).ccAssets).toEqual([])
    })

    test('keeps the replacement icon when thumbnail persistence fails', async () => {
        vi.spyOn(console, 'error').mockImplementation(() => {})
        mocks.selectSingleFile.mockResolvedValue({
            data: new Uint8Array([1, 2, 3]),
            name: 'new.png',
        })
        mocks.saveImage
            .mockResolvedValueOnce('assets/new.png')
            .mockRejectedValueOnce(new Error('thumbnail write failed'))
        installImageAndCanvasMocks()
        ;(DBState.db as any).characters = [{
            type: 'character',
            chaId: 'char-1',
            image: 'assets/old.png',
            imageThumbnail: 'assets/old.webp',
            imageThumbnailVersion: 3,
            imageThumbnailSource: 'assets/old.png',
            ccAssets: [],
        }]

        await expect(selectCharImg(0)).resolves.toBeUndefined()

        expect(DBState.db.characters[0].image).toBe('assets/new.png')
        expect(DBState.db.characters[0].imageThumbnail).toBe('')
        expect(DBState.db.characters[0].imageThumbnailSource).toBeUndefined()
        expect((DBState.db.characters[0] as any).ccAssets[0].uri).toBe('assets/old.png')
    })
})

describe('clearCharacterImageThumbnail', () => {
    test('clears a cached thumbnail when an icon is removed without replacement', () => {
        ;(DBState.db as any).characters = [{
            chaId: 'char-1',
            image: '',
            imageThumbnail: 'assets/old.webp',
            imageThumbnailVersion: 3,
            imageThumbnailSource: 'assets/old.png',
        }]

        clearCharacterImageThumbnail(0)

        expect(DBState.db.characters[0].imageThumbnail).toBe('')
        expect(DBState.db.characters[0].imageThumbnailVersion).toBeUndefined()
        expect(DBState.db.characters[0].imageThumbnailSource).toBeUndefined()
    })
})

describe('markCharacterImageThumbnailFailed', () => {
    test('clears the cached thumbnail and blocks regeneration for that source', async () => {
        mocks.readImage.mockResolvedValue(new Uint8Array([1, 2, 3]))
        ;(DBState.db as any).characters = [{
            chaId: 'char-1',
            image: 'assets/failed-source.png',
            imageThumbnail: 'assets/broken.webp',
            imageThumbnailVersion: 3,
            imageThumbnailSource: 'assets/failed-source.png',
        }]

        markCharacterImageThumbnailFailed(0)

        expect(DBState.db.characters[0].imageThumbnail).toBe('')
        await expect(ensureCharacterSidebarImageThumbnail(0)).resolves.toBe('')
        expect(mocks.readImage).not.toHaveBeenCalled()
        expect(mocks.saveImage).not.toHaveBeenCalled()
    })

    test.each([
        ['all images are hidden', { hideAllImages: true }, {}],
        ['the original is on screen', {}, { imageThumbnail: '', imageThumbnailVersion: undefined }],
    ])('changes nothing while %s', (_name, db, char) => {
        const before = {
            chaId: 'char-1',
            image: 'assets/icon.png',
            imageThumbnail: 'assets/thumb.webp',
            imageThumbnailVersion: 3,
            imageThumbnailSource: 'assets/icon.png',
            ...char,
        }
        Object.assign(DBState.db, db)
        ;(DBState.db as any).characters = [{ ...before }]

        markCharacterImageThumbnailFailed(0)

        expect(DBState.db.characters[0]).toEqual(before)
        expect(mocks.markCharactersForSave).not.toHaveBeenCalled()
    })

    test('still generates a thumbnail for a different source image', async () => {
        installImageAndCanvasMocks()
        mocks.readImage.mockResolvedValue(new Uint8Array([1, 2, 3]))
        ;(DBState.db as any).characters = [{
            chaId: 'char-1',
            image: 'assets/another-source.png',
        }]

        await expect(ensureCharacterSidebarImageThumbnail(0)).resolves.toBe('assets/thumbhash.png')

        expect(mocks.readImage).toHaveBeenCalledWith('assets/another-source.png')
        expect(DBState.db.characters[0].imageThumbnail).toBe('assets/thumbhash.png')
        expect(DBState.db.characters[0].imageThumbnailSource).toBe('assets/another-source.png')
    })
})

describe('makeGroupImage', () => {
    test('refreshes the group thumbnail cache when generating a group icon', async () => {
        installImageAndCanvasMocks()
        mocks.selectedCharIDValue = 0
        ;(DBState.db as any).characters = [{
            type: 'group',
            chaId: 'group-1',
            image: 'assets/group-old.png',
            imageThumbnail: 'assets/group-old.webp',
            imageThumbnailVersion: 3,
            imageThumbnailSource: 'assets/group-old.png',
            characters: ['member-1', 'member-2'],
        }]

        await makeGroupImage()

        expect(mocks.getFileSrc).toHaveBeenCalledWith('assets/member-1.png')
        expect(mocks.getFileSrc).toHaveBeenCalledWith('assets/member-2.png')
        expect(DBState.db.characters[0].image).toBe('assets/generated-group.png')
        expect(DBState.db.characters[0].imageThumbnail).toBe('assets/thumbhash.png')
        expect(DBState.db.characters[0].imageThumbnailVersion).toBe(3)
        expect(DBState.db.characters[0].imageThumbnailSource).toBe('assets/generated-group.png')
        expect(mocks.saveImage).toHaveBeenCalledWith(expect.any(Uint8Array))
        expect(mocks.saveImage).toHaveBeenCalledWith(expect.any(Uint8Array), 'thumbhash', 'thumbnail.png')
    })

    test('keeps the generated group icon when thumbnail persistence fails', async () => {
        vi.spyOn(console, 'error').mockImplementation(() => {})
        installImageAndCanvasMocks()
        mocks.saveImage
            .mockResolvedValueOnce('assets/generated-group.png')
            .mockRejectedValueOnce(new Error('thumbnail write failed'))
        mocks.selectedCharIDValue = 0
        ;(DBState.db as any).characters = [{
            type: 'group',
            chaId: 'group-1',
            image: 'assets/group-old.png',
            imageThumbnail: 'assets/group-old.webp',
            imageThumbnailVersion: 3,
            imageThumbnailSource: 'assets/group-old.png',
            characters: ['member-1'],
        }]

        await makeGroupImage()

        expect(DBState.db.characters[0].image).toBe('assets/generated-group.png')
        expect(DBState.db.characters[0].imageThumbnail).toBe('')
        expect(DBState.db.characters[0].imageThumbnailSource).toBeUndefined()
        expect(mocks.alertError).not.toHaveBeenCalled()
        expect(mocks.alertStoreSet).toHaveBeenLastCalledWith({ type: 'none', msg: '' })
    })
})
