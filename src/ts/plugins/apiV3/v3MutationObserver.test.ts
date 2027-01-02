import { afterEach, describe, expect, it, vi } from 'vitest'
import type { RisuPlugin } from '../plugins.svelte'

const hostState = vi.hoisted(() => ({
    apiFactory: undefined as any,
}))

vi.mock('./factory', () => ({
    SandboxHost: class {
        constructor(apiFactory: any) {
            hostState.apiFactory = apiFactory
        }

        run() {}

        terminate() {}
    },
}))

vi.mock('src/ts/stores.svelte', async () => {
    const { writable } = await import('svelte/store')
    const store = <T>(value: T) => writable(value)
    return {
        SizeStore: store({ w: 0, h: 0 }),
        loadedStore: store(false),
        DynamicGUI: store(false),
        sideBarClosing: store(false),
        sideBarStore: store(false),
        selectedCharID: store(-1),
        CurrentTriggerIdStore: store(null),
        CharEmotion: store({}),
        ViewBoxsize: store({ width: 192, height: 192 }),
        settingsOpen: store(false),
        botMakerMode: store(false),
        moduleBackgroundEmbedding: store(''),
        openPresetList: store(false),
        openPersonaList: store(false),
        bookmarkListOpen: store(false),
        MobileGUI: store(false),
        MobileGUIStack: store(0),
        MobileSideBar: store(0),
        SettingsMenuIndex: store(-1),
        ReloadGUIPointer: store(0),
        ReloadChatPointer: store({}),
        ScrollToMessageStore: { value: -1 },
        OpenRealmStore: store(false),
        RealmInitialOpenChar: store(null),
        ShowRealmFrameStore: store(''),
        PlaygroundStore: store(0),
        HideIconStore: store(false),
        CustomCSSStore: store(''),
        SafeModeStore: store(false),
        MobileSearch: store(''),
        CharConfigSubMenu: store(0),
        CustomGUISettingMenuStore: store(false),
        alertStore: store({ type: 'none', msg: 'n' }),
        hypaV3ModalOpen: store(false),
        hypaV3ProgressStore: store({ open: false, miniMsg: '', msg: '', subMsg: '' }),
        selIdState: { selId: -1 },
        DBState: { db: {} },
        LoadingStatusState: { text: '' },
        QuickSettings: { open: false, index: 0 },
        pluginAlertModalStore: { open: false, errors: [] },
        disableHighlight: store(true),
        additionalSettingsMenu: [],
        additionalFloatingActionButtons: [],
        additionalHamburgerMenu: [],
        additionalChatMenu: [],
        chatPanelStore: [],
        bodyIntercepterStore: [],
        easyPanelStore: { open: false },
        popupStore: { open: false, children: null, mouseX: 0, mouseY: 0, openId: 0 },
        popUpEditorStore: { open: false, value: '', mode: 'default', language: 'markdown' },
        loadoutModalStore: { open: false },
        onboardingModalStore: { open: false },
        irisStore: { open: false },
        customSideBarConfigDialogStore: { open: false },
        hotReloading: [],
    }
})

vi.mock('./pluginPermissionPrompt', () => ({
    askPluginPermission: vi.fn(async () => 'reload'),
}))

import { hasher } from 'src/ts/parser/parser.svelte'
import { changePluginPermission } from './pluginPermissionStore'
import { askPluginPermission } from './pluginPermissionPrompt'
import { pluginV2 } from '../plugins.svelte'
import { bodyIntercepterStore } from 'src/ts/stores.svelte'
import { executePluginV3, getV3PluginInstance } from './v3.svelte'

const waitForMutationDelivery = () => new Promise<void>((resolve) => {
    setTimeout(resolve, 0)
})

const plugin: RisuPlugin = {
    name: 'mutation-observer-regression',
    script: '',
    arguments: {},
    realArg: {},
    customLink: [],
    argMeta: {},
    version: '3.0',
}

const describeRecords = (records: any) => {
    const batch = []
    for(let i = 0; i < records.length(); i++){
        const record = records.at(i)
        const target = record.getTarget()
        const addedNodes = record.getAddedNodes()
        const removedNodes = record.getRemovedNodes()
        const describeNodes = (nodes: any) => {
            const described = []
            for(let j = 0; j < nodes.length(); j++){
                const node = nodes.at(j)
                described.push({
                    nodeName: node.nodeName(),
                    nodeType: node.nodeType(),
                    outerHTML: node.getOuterHTML(),
                })
            }
            return described
        }
        batch.push({
            type: record.getType(),
            target: {
                nodeName: target.nodeName(),
                nodeType: target.nodeType(),
                outerHTML: target.getOuterHTML(),
                innerHTML: target.getInnerHTML(),
                textContent: target.textContent(),
            },
            added: describeNodes(addedNodes),
            removed: describeNodes(removedNodes),
        })
    }
    return batch
}

describe('V3 SafeMutationObserver', () => {
    afterEach(() => {
        getV3PluginInstance(plugin.name)?.host.terminate()
        document.body.innerHTML = ''
    })

    it('normalizes text targets, preserves element targets, and drops only detached records', async () => {
        document.body.innerHTML = '<div id="mutation-root"><span id="text-parent">initial</span></div>'
        await executePluginV3(plugin)

        // The happy-dom iframe implementation does not execute srcdoc scripts. Capture the
        // API factory passed to the real V3 host so this test still uses the public observer API
        // without exporting SafeMutationObserver or changing the plugin surface.
        const apiFactory = hostState.apiFactory
        const rootDocument = await apiFactory.getRootDocument()
        const observedElement = rootDocument.querySelector('#mutation-root')
        const batches: any[] = []
        const observer = apiFactory.createMutationObserver((records: any) => {
            batches.push(describeRecords(records))
        })
        await observer.observe(observedElement, {
            characterData: true,
            childList: true,
            subtree: true,
        })

        const root = document.querySelector('#mutation-root') as HTMLElement
        const textParent = document.querySelector('#text-parent') as HTMLElement
        const textNode = textParent.firstChild as Text

        textNode.data = 'character-data-only'
        await waitForMutationDelivery()
        expect(batches[0]).toEqual([{
            type: 'characterData',
            target: {
                nodeName: 'SPAN',
                nodeType: 1,
                outerHTML: '<span id="text-parent">character-data-only</span>',
                innerHTML: 'character-data-only',
                textContent: 'character-data-only',
            },
            added: [],
            removed: [],
        }])

        textNode.data = 'mixed-character-data'
        const addedElement = document.createElement('b')
        addedElement.textContent = 'mixed-child'
        root.append(addedElement)
        await waitForMutationDelivery()
        expect(batches).toHaveLength(2)
        const mixedBatch = batches[1]

        expect(mixedBatch).toContainEqual({
            type: 'characterData',
            target: {
                nodeName: 'SPAN',
                nodeType: 1,
                outerHTML: '<span id="text-parent">mixed-character-data</span>',
                innerHTML: 'mixed-character-data',
                textContent: 'mixed-character-data',
            },
            added: [],
            removed: [],
        })
        expect(mixedBatch).toContainEqual({
            type: 'childList',
            target: {
                nodeName: 'DIV',
                nodeType: 1,
                outerHTML: '<div id="mutation-root" x-identifier=""><span id="text-parent">mixed-character-data</span><b>mixed-child</b></div>',
                innerHTML: '<span id="text-parent">mixed-character-data</span><b>mixed-child</b>',
                textContent: 'mixed-character-datamixed-child',
            },
            added: [{
                nodeName: 'B',
                nodeType: 1,
                outerHTML: '<b>mixed-child</b>',
            }],
            removed: [],
        })

        let deliverSyntheticMutations: ((mutations: MutationRecord[]) => void) | undefined
        class SyntheticMutationObserver {
            constructor(callback: (mutations: MutationRecord[]) => void) {
                deliverSyntheticMutations = callback
            }

            observe() {}

            disconnect() {}
        }

        const nativeMutationObserver = globalThis.MutationObserver
        globalThis.MutationObserver = SyntheticMutationObserver as unknown as typeof MutationObserver
        try {
            const detachedObserver = apiFactory.createMutationObserver((records: any) => {
                batches.push(describeRecords(records))
            })
            await detachedObserver.observe(observedElement, {
                characterData: true,
                childList: true,
                subtree: true,
            })

            const detachedText = document.createTextNode('detached-text-change')
            const emptyNodeList = [] as unknown as NodeList
            deliverSyntheticMutations?.([
                {
                    type: 'characterData',
                    target: detachedText,
                    addedNodes: emptyNodeList,
                    removedNodes: emptyNodeList,
                } as unknown as MutationRecord,
                {
                    type: 'childList',
                    target: root,
                    addedNodes: emptyNodeList,
                    removedNodes: emptyNodeList,
                } as unknown as MutationRecord,
            ])
        } finally {
            globalThis.MutationObserver = nativeMutationObserver
        }

        expect(batches).toHaveLength(3)
        const detachedBatch = batches[2]
        expect(detachedBatch).toHaveLength(1)
        expect(detachedBatch).toContainEqual({
            type: 'childList',
            target: {
                nodeName: 'DIV',
                nodeType: 1,
                outerHTML: '<div id="mutation-root" x-identifier=""><span id="text-parent">mixed-character-data</span><b>mixed-child</b></div>',
                innerHTML: '<span id="text-parent">mixed-character-data</span><b>mixed-child</b>',
                textContent: 'mixed-character-datamixed-child',
            },
            added: [],
            removed: [],
        })
    })
})

describe('V3 permission expiry on existing plugin instances', () => {
    afterEach(() => {
        vi.useRealTimers()
        vi.restoreAllMocks()
        document.body.innerHTML = ''
    })

    it('removes only the revoked plugin’s UI and preserves nested app and other plugin nodes', async () => {
        const script = 'owned-dom'
        const hash = await hasher(new TextEncoder().encode(script))
        document.body.innerHTML = '<main><button>App</button></main>'
        const button = document.querySelector('button')
        await executePluginV3({ ...plugin, name: script, script })
        const root = await hostState.apiFactory.getRootDocument()
        const main = root.querySelector('main')
        const panel = root.createElement('div')
        panel.setInnerHTML('Plugin text')
        panel.appendChild(root.createElement('span'))
        main.appendChild(panel)
        main.appendChild(panel.cloneNode(true))
        const appButton = root.querySelector('button')
        appButton.setTextContent('App label')
        panel.appendChild(appButton)
        panel.appendChild(root.createAnchorElement('https://example.org'))
        root.querySelector('span').setOuterHTML('<b>Label</b> and text')

        await executePluginV3({ ...plugin, name: 'other-dom', script: 'other-dom' })
        const other = await hostState.apiFactory.getRootDocument()
        const item = other.createElement('div')
        item.setTextContent('Other plugin')
        other.querySelector('main div').appendChild(item)

        const revoke = changePluginPermission(hash, 'mainDom', 'revoke')
        expect(document.querySelector('main')?.innerHTML).toBe('<button>App label</button><div>Other plugin</div>')
        expect(document.querySelector('button')).toBe(button)
        expect(item.textContent()).toBe('Other plugin')
        expect(() => panel.remove()).not.toThrow()
        expect(() => main.removeChild(panel)).not.toThrow()
        expect(() => main.remove()).toThrow(/expired/)
        await revoke
    })

    it('cleans up idle plugin UI only at the latest deadline and cancels timers on unload', async () => {
        const script = 'idle-expiry'
        const hash = await hasher(new TextEncoder().encode(script))
        await executePluginV3({ ...plugin, name: script, script })
        const root = await hostState.apiFactory.getRootDocument()
        const body = root.querySelector('body')
        const panel = root.createElement('div')
        panel.setClassName('plugin-panel')
        body.appendChild(panel)
        vi.useFakeTimers()
        await changePluginPermission(hash, 'mainDom', 'day')
        await changePluginPermission(hash, 'mainDom', 'thirtyDays')
        vi.advanceTimersByTime(30 * 86_400_000 - 1)
        expect(document.querySelector('.plugin-panel')).toBeTruthy()
        vi.advanceTimersByTime(1)
        expect(document.querySelector('.plugin-panel')).toBeNull()
        expect(() => body.remove()).toThrow(/expired/)
        await changePluginPermission(hash, 'mainDom', 'day')
        body.appendChild(panel)
        getV3PluginInstance(script)!.dom.dispose()
        expect(document.querySelector('.plugin-panel')).toBeNull()
        expect(vi.getTimerCount()).toBe(0)
        expect(() => body.remove()).toThrow(/expired/)
    })

    it('stops existing DOM handles and passive listeners without prompting on each event', async () => {
        const clock = vi.spyOn(Date, 'now').mockReturnValue(1_800_000_000_000)
        const prompt = vi.mocked(askPluginPermission).mockClear().mockResolvedValueOnce('day')
        document.body.innerHTML = '<div id="observed"></div>'
        await executePluginV3({ ...plugin, name: 'dom-expiry', script: 'dom-expiry' })
        const api = hostState.apiFactory
        const root = await api.getRootDocument()
        const dialog = document.createElement('dialog')
        dialog.setAttribute('data-risu-permission-prompt', '')
        dialog.innerHTML = '<button>Allow</button>'
        document.body.appendChild(dialog)
        expect(root.querySelector('dialog button')).toBeNull()
        expect(root.querySelectorAll('button').length()).toBe(0)
        const button = document.createElement('button')
        button.textContent = 'App action'
        document.body.appendChild(button)
        expect(root.querySelector('button').textContent()).toBe('App action')
        expect(root.querySelectorAll('button').length()).toBe(1)
        const element = root.querySelector('#observed')
        const clicked = vi.fn()
        const observed = vi.fn()
        const observer = api.createMutationObserver(observed)
        observer.observe(element, { childList: true })
        await element.addEventListener('click', clicked)
        const target = document.getElementById('observed')!
        target.click()
        target.textContent = 'before'
        await waitForMutationDelivery()
        expect(element.textContent()).toBe('before')
        expect(clicked).toHaveBeenCalledOnce()
        expect(observed).toHaveBeenCalledOnce()
        clock.mockReturnValue(1_800_000_000_000 + 86_400_000)
        target.click()
        target.textContent = 'after'
        await waitForMutationDelivery()
        expect(clicked).toHaveBeenCalledOnce()
        expect(observed).toHaveBeenCalledOnce()
        expect(() => element.textContent()).toThrow(/expired/)
        expect(() => root.querySelector('#observed')).toThrow(/expired/)
        expect(prompt).toHaveBeenCalledOnce()
        prompt.mockResolvedValueOnce(false)
        expect(await api.getRootDocument()).toBeNull()
        expect(prompt).toHaveBeenCalledTimes(2)
        observer.disconnect()
    })

    it('applies settings changes to existing DOM and chat handles without restarting the plugin', async () => {
        const script = 'settings-changes'
        const hash = await hasher(new TextEncoder().encode(script))
        const prompt = vi.mocked(askPluginPermission).mockClear()
        await executePluginV3({ ...plugin, name: script, script })
        const api = hostState.apiFactory
        const root = await api.getRootDocument()
        const change = vi.fn(() => 'changed')
        await api.addRisuReplacer('afterRequest', change)
        const replace = [...pluginV2.replacerafterRequest][0]
        await changePluginPermission(hash, 'mainDom', 'revoke')
        expect(() => root.querySelector('body')).toThrow()
        expect(await api.getRootDocument()).toBeNull()
        expect(await replace('original', 'model')).toBe('changed')
        await changePluginPermission(hash, 'replacer', 'revoke')
        expect(await replace('original', 'model')).toBe('original')
        await changePluginPermission(hash, 'mainDom', 'day')
        await changePluginPermission(hash, 'replacer', 'reload')
        expect(root.querySelector('body')).toBeTruthy()
        expect(await replace('original', 'model')).toBe('changed')
        expect(prompt).toHaveBeenCalledTimes(2)
        api.removeRisuReplacer('afterRequest', change)
    })

    it('rechecks chat hooks after expiry and preserves the original content when denied', async () => {
        const clock = vi.spyOn(Date, 'now').mockReturnValue(1_800_000_000_000)
        const prompt = vi.mocked(askPluginPermission).mockClear().mockResolvedValueOnce('day')
        await executePluginV3({ ...plugin, name: 'chat-expiry', script: 'chat-expiry' })
        const api = hostState.apiFactory
        expect(await api.requestPluginPermission('replacer')).toBe(true)
        const change = vi.fn(() => 'changed')
        const listen = vi.fn()
        await api.addRisuReplacer('afterRequest', change)
        await api.addRisuChatListener('output', listen)
        const { id } = await api.registerBodyIntercepter(change)
        const replace = [...pluginV2.replacerafterRequest][0]
        expect(await replace('original', 'model')).toBe('changed')
        expect(prompt).toHaveBeenCalledOnce()
        clock.mockReturnValue(1_800_000_000_000 + 86_400_000)
        prompt.mockResolvedValueOnce(false)
        expect(await replace('original', 'model')).toBe('original')
        expect(await bodyIntercepterStore[0].callback('body', 'model')).toBe('body')
        await [...pluginV2.chatOutput][0]({} as any)
        expect(listen).not.toHaveBeenCalled()
        expect(change).toHaveBeenCalledOnce()
        expect(prompt).toHaveBeenCalledTimes(2)
        api.removeRisuReplacer('afterRequest', change)
        api.removeRisuChatListener('output', listen)
        api.unregisterBodyIntercepter(id)
        expect(pluginV2.replacerafterRequest.size).toBe(0)
        expect(pluginV2.chatOutput.size).toBe(0)
        expect(bodyIntercepterStore).toHaveLength(0)
    })
})
