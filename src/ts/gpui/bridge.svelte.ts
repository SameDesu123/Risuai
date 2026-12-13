// Bridge between the Risuai engine running in the webview and the native GPUI
// chat screen of the desktop wrapper (src-gpui). Loaded only when the page runs
// inside that wrapper (globalThis.__RISU_GPUI__).
//
// The engine stays here: this module reads the reactive database, renders
// messages through the same parser as the web UI, flattens the HTML into plain
// text blocks, and posts them to Rust. Rust sends user actions back through
// window.__risuGpui.handle(), and they run through the same functions the web
// chat screen calls.

import { get } from 'svelte/store'
import { v4 } from 'uuid'
import { language } from '../../lang'
import {
    DBState,
    selIdState,
    loadedStore,
    ReloadGUIPointer,
    ReloadChatPointer,
    alertStore,
    settingsOpen,
    CustomGUISettingMenuStore,
    createSimpleCharacter,
} from '../stores.svelte'
import { doingChat, sendChat } from '../process/index.svelte'
import { risuChatParser, processScript } from '../process/scripts'
import { ParseMarkdown } from '../parser/parser.svelte'
import { getModelInfo } from '../model/modellist'
import { runTrigger } from '../process/triggers'
import { Prereroll, PreUnreroll } from '../process/prereroll'
import { processMultiCommand } from '../process/command'
import { ConnectionOpenStore } from '../sync/multiuser'
import { coldStorageHeader, preLoadChat } from '../process/coldstorage.svelte'
import { changeChar } from '../characters'
import { aiLawApplies, changeChatTo } from '../globalApi.svelte'
import { alertConfirm, alertError } from '../alert'
import { findCharacterbyId, sleep } from '../util'
import type { character, groupChat, Message } from '../storage/database.svelte'
import sendSound from '../../etc/send.mp3'
import { htmlToBlocks, normalizeColor, plainBlocks, type Block } from './blocks'

// ---------------------------------------------------------------------------
// Transport

const w = window as any

// The wrapper puts a per-launch token on the main frame before any page script
// runs. Keep it in this closure and take it off the window, so that frames and
// later scripts cannot post messages Rust would accept.
const ipcToken: string = typeof w.__RISU_GPUI_IPC__ === 'string' ? w.__RISU_GPUI_IPC__ : ''
try {
    delete w.__RISU_GPUI_IPC__
} catch {
    w.__RISU_GPUI_IPC__ = undefined
}

function post(message: Record<string, unknown>) {
    if (!ipcToken || typeof w.ipc?.postMessage !== 'function') {
        return
    }
    try {
        w.ipc.postMessage(JSON.stringify({ k: ipcToken, ...message }))
    } catch (error) {
        console.error('[gpui] post failed', error)
    }
}

// ---------------------------------------------------------------------------
// Rendering

const renderCache = new Map<string, Block[]>()
const RENDER_CACHE_LIMIT = 400

async function renderBlocks(
    text: string,
    index: number,
    role: 'user' | 'char',
    name: string,
    simpleChar: ReturnType<typeof createSimpleCharacter>,
    firstMessage: boolean,
    cache: boolean,
): Promise<Block[]> {
    const cacheKey = `${index}\u0001${role}\u0001${name}\u0001${firstMessage ? 1 : 0}\u0001${text}`
    const hit = renderCache.get(cacheKey)
    if (hit) {
        return hit
    }
    let blocks: Block[]
    try {
        const cbsConditions = { firstmsg: firstMessage, chatRole: role }
        const display = risuChatParser(text, {
            chara: name,
            chatID: index,
            rmVar: true,
            visualize: true,
            cbsConditions,
        })
        const html = await ParseMarkdown(display, simpleChar, 'normal', index, cbsConditions)
        blocks = htmlToBlocks(html)
    } catch (error) {
        console.error('[gpui] render failed', error)
        blocks = plainBlocks(text)
    }
    if (cache) {
        renderCache.set(cacheKey, blocks)
        if (renderCache.size > RENDER_CACHE_LIMIT) {
            const oldest = renderCache.keys().next().value
            if (oldest !== undefined) {
                renderCache.delete(oldest)
            }
        }
    }
    return blocks
}

// ---------------------------------------------------------------------------
// State helpers

function currentCharacter(): character | groupChat | null {
    return DBState.db?.characters?.[selIdState.selId] ?? null
}

function currentChat() {
    const char = currentCharacter()
    return char?.chats?.[char.chatPage] ?? null
}

function imagePath(path: string | undefined | null): string {
    if (!path || DBState.db?.hideAllImages) {
        return ''
    }
    return path
}

function currentPersona(chat: { bindedPersona?: string } | null) {
    const db = DBState.db
    const bound = chat?.bindedPersona
    if (bound) {
        const persona = db.personas?.find((p) => p.id === bound)
        if (persona) {
            return { name: persona.name, icon: persona.icon }
        }
    }
    const persona = db.personas?.[db.selectedPersona]
    return { name: db.username, icon: persona?.icon ?? db.userIcon ?? '' }
}

function legalConfigured(): boolean {
    return !!(import.meta.env.VITE_RISU_LEGAL_CONFIGURED || (globalThis as any).__RISU_LEGAL_CONFIGURED__)
}

function readTheme() {
    const style = getComputedStyle(document.documentElement)
    const color = (name: string) => normalizeColor(style.getPropertyValue(name))
    return {
        bg: color('--risu-theme-bgcolor'),
        darkbg: color('--risu-theme-darkbg'),
        border: color('--risu-theme-borderc'),
        selected: color('--risu-theme-selected'),
        red: color('--risu-theme-draculared'),
        text: color('--risu-theme-textcolor'),
        text2: color('--risu-theme-textcolor2'),
        darkborder: color('--risu-theme-darkborderc'),
        darkbutton: color('--risu-theme-darkbutton'),
        standard: color('--FontColorStandard'),
        italic: color('--FontColorItalic'),
        bold: color('--FontColorBold'),
        italicBold: color('--FontColorItalicBold'),
        quote1: color('--FontColorQuote1'),
        quote2: color('--FontColorQuote2'),
    }
}

// ---------------------------------------------------------------------------
// App state push

let appDirty = false
let appTimer: ReturnType<typeof setTimeout> | null = null
let lastAppJson = ''

function buildAppState() {
    const db = DBState.db
    const loaded = get(loadedStore)
    let reason: string | null = null
    if (!legalConfigured()) {
        reason = 'legal'
    } else if (!loaded || !db) {
        reason = 'loading'
    } else if (!db.didFirstSetup) {
        reason = 'setup'
    } else if (get(CustomGUISettingMenuStore)) {
        reason = 'custom'
    }

    if (reason) {
        return { t: 'app', ready: false, reason }
    }

    const characters = (db.characters ?? [])
        .map((char, index) => ({ char, index }))
        .filter(({ char }) => char && !char.trashTime)
        .sort((a, b) => {
            const diff = (b.char.lastInteraction ?? 0) - (a.char.lastInteraction ?? 0)
            if (diff !== 0) {
                return diff
            }
            return (a.char.name ?? '').localeCompare(b.char.name ?? '')
        })
        .map(({ char, index }) => ({
            index,
            name: char.name || 'Unnamed',
            avatar: imagePath(char.image),
            group: char.type === 'group',
        }))

    const char = currentCharacter()
    const chat = currentChat()
    const persona = currentPersona(chat)

    return {
        t: 'app',
        ready: true,
        reason: null,
        lang: db.language ?? 'en',
        sendWithEnter: db.sendWithEnter ?? true,
        aiLaw: aiLawApplies(),
        // The settings screen is part of the web UI: the wrapper shows it while open.
        settings: get(settingsOpen),
        theme: readTheme(),
        strings: {
            newChat: language.newChat,
            chatList: language.chatList,
            character: language.character,
            confirm: language.confirm,
            cancel: language.cancel,
            remove: language.remove,
            edit: language.edit,
            copy: language.copy,
            loadMore: language.loadMore,
            settings: language.settings,
            aiGenerationWarning: language.aiGenerationWarning,
            generatedByAIDisclaimer: language.generatedByAIDisclaimer,
            continueResponse: language.continueResponse,
            loadingChatData: language.loadingChatData,
        },
        characters,
        selected: char ? selIdState.selId : -1,
        selectedName: char?.name ?? '',
        selectedAvatar: imagePath(char?.image),
        chats: (char?.chats ?? []).map((c, index) => ({ index, name: c.name || `Chat ${index + 1}` })),
        chatPage: char?.chatPage ?? -1,
        busy: get(doingChat),
        userName: persona.name ?? '',
        userAvatar: imagePath(persona.icon),
    }
}

function scheduleApp() {
    appDirty = true
    if (appTimer) {
        return
    }
    appTimer = setTimeout(() => {
        appTimer = null
        if (!appDirty) {
            return
        }
        appDirty = false
        pushAppNow()
    }, 30)
}

function pushAppNow(force = false) {
    try {
        const state = buildAppState()
        const json = JSON.stringify(state)
        if (!force && json === lastAppJson) {
            return
        }
        lastAppJson = json
        post(state)
    } catch (error) {
        console.error('[gpui] app state failed', error)
    }
}

// ---------------------------------------------------------------------------
// Chat push

const CHUNK = 50
const MIN_CHAT_INTERVAL = 60

interface SentMessage {
    data: string
    role: string
    name: string
    avatar: string
    model: string
    flags: number
    time: number
    json: string
}

let nativeActive = false
let chatKey = ''
let windowSize = CHUNK
let forceFull = true
let rerenderAll = false
const sentMessages = new Map<number, SentMessage>()
let sentFirstJson = ''
let sentNotice = ''
let chatDirty = false
let chatBusy = false
let lastChatPush = 0
const coldLoading = new Set<string>()

function resetChatTracking() {
    sentMessages.clear()
    sentFirstJson = ''
    sentNotice = ''
}

function scheduleChat() {
    chatDirty = true
    if (chatBusy || !nativeActive) {
        return
    }
    chatBusy = true
    const wait = Math.max(0, MIN_CHAT_INTERVAL - (performance.now() - lastChatPush))
    setTimeout(runChat, wait)
}

async function runChat() {
    try {
        while (chatDirty && nativeActive) {
            chatDirty = false
            await pushChat()
            lastChatPush = performance.now()
            if (chatDirty) {
                await sleep(MIN_CHAT_INTERVAL)
            }
        }
    } catch (error) {
        console.error('[gpui] chat push failed', error)
    } finally {
        chatBusy = false
    }
}

function loadColdChat(charIndex: number, chatIndex: number) {
    const key = `${charIndex}:${chatIndex}`
    if (coldLoading.has(key)) {
        return
    }
    coldLoading.add(key)
    preLoadChat(charIndex, chatIndex)
        .catch((error) => alertError(error))
        .finally(() => {
            coldLoading.delete(key)
            forceFull = true
            scheduleChat()
        })
}

function messageFlags(message: Message) {
    return (message.disabled ? 1 : 0) | (message.isComment ? 2 : 0)
}

async function pushChat() {
    const char = currentCharacter()
    const chat = currentChat()
    if (!get(loadedStore) || !char || !chat) {
        if (chatKey !== '' || forceFull) {
            chatKey = ''
            forceFull = false
            resetChatTracking()
            post({ t: 'chat', key: '', full: true, start: 0, total: 0, items: [], hasFirst: false, streaming: false })
        }
        return
    }

    const charIndex = selIdState.selId
    const chatIndex = char.chatPage
    const key = `${charIndex}\u0000${char.chaId}\u0000${chat.id ?? chatIndex}`
    let full = forceFull
    if (key !== chatKey) {
        chatKey = key
        windowSize = CHUNK
        full = true
    }
    if (full) {
        resetChatTracking()
        forceFull = false
    }

    if (chat.message?.[0]?.data?.startsWith(coldStorageHeader)) {
        loadColdChat(charIndex, chatIndex)
        if (sentNotice !== language.loadingChatData || full) {
            resetChatTracking()
            sentNotice = language.loadingChatData
            post({
                t: 'chat',
                key,
                full: true,
                start: 0,
                total: 0,
                items: [],
                hasFirst: false,
                streaming: false,
                notice: sentNotice,
            })
        }
        forceFull = true
        return
    }
    if (sentNotice) {
        full = true
        resetChatTracking()
    }

    const rerender = rerenderAll
    rerenderAll = false

    const messages = chat.message
    const total = messages.length
    const start = Math.max(0, total - windowSize)
    const simpleChar = createSimpleCharacter(char)
    const persona = currentPersona(chat)
    const streaming = get(doingChat)
    const userAvatar = imagePath(persona.icon)
    const charAvatar = imagePath(char.image)
    const items: unknown[] = []

    for (let i = start; i < total; i++) {
        const message = messages[i]
        if (!message) {
            continue
        }
        const role = message.role === 'user' ? 'user' : 'char'
        const name = role === 'user' ? persona.name : char.name
        const avatar = role === 'user' ? userAvatar : charAvatar
        const model = message.generationInfo?.model ?? ''
        const flags = messageFlags(message)
        const time = message.time ?? 0
        const data = message.data ?? ''
        const previous = sentMessages.get(i)
        if (
            previous &&
            !rerender &&
            previous.data === data &&
            previous.role === role &&
            previous.name === name &&
            previous.avatar === avatar &&
            previous.model === model &&
            previous.flags === flags &&
            previous.time === time
        ) {
            continue
        }
        const live = streaming && i === total - 1
        const blocks = await renderBlocks(data, i, role, name, simpleChar, false, !live)
        if (chatKey !== key) {
            // The chat changed while rendering: start over on the next run.
            chatDirty = true
            forceFull = true
            return
        }
        const view = {
            i,
            r: role,
            n: name,
            a: avatar,
            raw: data,
            b: blocks,
            m: model ? getModelInfo(model).shortName || model : '',
            t: time,
            c: !!message.isComment,
            d: !!message.disabled,
        }
        const json = JSON.stringify(view)
        if (previous && previous.json === json) {
            sentMessages.set(i, { ...previous, data, role, name, avatar, model, flags, time })
            continue
        }
        sentMessages.set(i, { data, role, name, avatar, model, flags, time, json })
        items.push(view)
    }
    for (const index of Array.from(sentMessages.keys())) {
        if (index < start || index >= total) {
            sentMessages.delete(index)
        }
    }

    let first: unknown = undefined
    const hasFirst = start === 0 && char.type !== 'group'
    if (hasFirst) {
        const fmIndex = chat.fmIndex ?? -1
        const greetings = char.alternateGreetings ?? []
        const text = (fmIndex === -1 ? char.firstMessage : greetings[fmIndex]) ?? ''
        const blocks = await renderBlocks(text, -1, 'char', char.name, simpleChar, true, true)
        if (chatKey !== key) {
            chatDirty = true
            forceFull = true
            return
        }
        const view = {
            i: -1,
            r: 'char',
            n: char.name,
            a: charAvatar,
            raw: text,
            b: blocks,
            page: fmIndex + 2,
            pages: greetings.length + 1,
            warn: total === 0 && aiLawApplies(),
        }
        const json = JSON.stringify(view)
        if (json !== sentFirstJson || full) {
            sentFirstJson = json
            first = view
        }
    } else {
        sentFirstJson = ''
    }

    post({
        t: 'chat',
        key,
        full,
        start,
        total,
        items,
        hasFirst,
        first,
        streaming,
        notice: '',
    })
}

// ---------------------------------------------------------------------------
// Alert forwarding

const NATIVE_ALERTS = new Set(['none', 'normal', 'error', 'ask', 'input', 'select', 'toast', 'wait', 'wait2', 'progress', 'markdown'])
let alertSeq = 0

async function pushAlert() {
    const alert = get(alertStore) as {
        type: string
        msg: string
        submsg?: string
        datalist?: [string, string][]
        defaultValue?: string
    }
    const seq = ++alertSeq
    const type = alert?.type ?? 'none'
    if (!NATIVE_ALERTS.has(type)) {
        post({ t: 'alert', kind: 'web', type, msg: '' })
        return
    }
    const payload: Record<string, unknown> = {
        t: 'alert',
        kind: type,
        msg: alert.msg ?? '',
        sub: alert.submsg ?? '',
    }
    if (type === 'select') {
        let msg = alert.msg ?? ''
        let title = ''
        if (msg.startsWith('__DISPLAY__')) {
            const parts = msg.substring(11).split('||')
            title = parts.shift() ?? ''
            msg = parts.join('||')
        }
        payload.msg = title
        payload.options = msg.split('||')
    } else if (type === 'input') {
        payload.def = alert.defaultValue ?? ''
        payload.options = (alert.datalist ?? []).map((item) => item[0])
    } else if (type === 'markdown') {
        try {
            payload.blocks = htmlToBlocks(await ParseMarkdown(alert.msg ?? ''))
        } catch {
            payload.blocks = plainBlocks(alert.msg ?? '')
        }
        if (seq !== alertSeq) {
            return
        }
    }
    post(payload)
}

// ---------------------------------------------------------------------------
// Actions, mirroring DefaultChatScreen.svelte

let rerolls: Message[][] = []
let rerollId = -1
let lastCharId = -1
let abortController: AbortController | null = null

function chatMessages(): Message[] {
    return currentChat()?.message ?? []
}

async function sendChatMain(continued = false) {
    const sel = selIdState.selId
    const char = DBState.db.characters[sel]
    const previousLength = char.chats[char.chatPage].message.length
    abortController = new AbortController()
    try {
        await sendChat(-1, {
            signal: abortController.signal,
            continue: continued,
        })
        const after = DBState.db.characters[sel].chats[DBState.db.characters[sel].chatPage].message
        if (previousLength < after.length) {
            rerolls.push(safeStructuredClone(after.slice(previousLength)))
            rerollId = rerolls.length - 1
        }
    } catch (error) {
        console.error(error)
        alertError(error)
    }
    lastCharId = sel
    doingChat.set(false)
    if (DBState.db.playMessage) {
        const audio = new Audio(sendSound)
        audio.play().catch(() => {})
    }
}

async function sendMain(input: string, continueResponse: boolean) {
    const sel = selIdState.selId
    if (get(doingChat) || !DBState.db.characters[sel]) {
        return
    }
    if (lastCharId !== sel) {
        rerolls = []
        rerollId = -1
    }
    let messageInput = input

    let cha = DBState.db.characters[sel].chats[DBState.db.characters[sel].chatPage].message

    if (messageInput.startsWith('/')) {
        const commandProcessed = await processMultiCommand(messageInput)
        if (commandProcessed !== false) {
            return
        }
    }

    if (messageInput === '') {
        if (DBState.db.characters[sel].type !== 'group') {
            if (cha.length === 0 || cha[cha.length - 1].role !== 'user') {
                if (DBState.db.useSayNothing) {
                    cha.push({
                        role: 'user',
                        data: '*says nothing*',
                        name: get(ConnectionOpenStore) ? DBState.db.username : null,
                    })
                }
            }
        }
    } else {
        const char = DBState.db.characters[sel]
        if (char.type === 'character') {
            const triggerResult = await runTrigger(char, 'input', { chat: char.chats[char.chatPage] })
            if (triggerResult) {
                cha = triggerResult.chat.message
            }
            cha.push({
                role: 'user',
                data: await processScript(char, messageInput, 'editinput'),
                time: Date.now(),
                name: get(ConnectionOpenStore) ? DBState.db.username : null,
            })
        } else {
            cha.push({
                role: 'user',
                data: messageInput,
                time: Date.now(),
                name: get(ConnectionOpenStore) ? DBState.db.username : null,
            })
        }
    }
    messageInput = ''
    DBState.db.characters[sel].chats[DBState.db.characters[sel].chatPage].message = cha
    rerolls = []
    await sleep(10)
    await sendChatMain(continueResponse)
}

function replaceTail(rerollData: Message[]) {
    const sel = selIdState.selId
    const chat = DBState.db.characters[sel].chats[DBState.db.characters[sel].chatPage]
    const msgs = chat.message
    for (let i = 0; i < rerollData.length; i++) {
        msgs[msgs.length - rerollData.length + i] = rerollData[i]
    }
    chat.message = msgs
}

async function reroll() {
    const sel = selIdState.selId
    if (get(doingChat) || !DBState.db.characters[sel]) {
        return
    }
    if (lastCharId !== sel) {
        rerolls = []
        rerollId = -1
    }
    const chat = DBState.db.characters[sel].chats[DBState.db.characters[sel].chatPage]
    const genId = chat.message.at(-1)?.generationInfo?.generationId
    if (genId) {
        const r = Prereroll(genId)
        if (r) {
            chat.message[chat.message.length - 1].data = r
            return
        }
    }
    if (rerollId < rerolls.length - 1) {
        if (Array.isArray(rerolls[rerollId + 1])) {
            rerollId += 1
            replaceTail(safeStructuredClone(rerolls[rerollId]))
        }
        return
    }
    if (rerolls.length === 0) {
        rerolls.push(safeStructuredClone([chat.message.at(-1)]))
        rerollId = rerolls.length - 1
    }
    const cha = safeStructuredClone(chat.message)
    if (cha.length === 0) {
        return
    }
    const saying = cha[cha.length - 1].saying
    let sayingQu = 2
    while (cha[cha.length - 1].role !== 'user') {
        if (cha[cha.length - 1].saying === saying) {
            sayingQu -= 1
            if (sayingQu === 0) {
                break
            }
        }
        const msg = cha.pop()
        if (!msg) {
            return
        }
    }
    chat.message = cha
    await sendChatMain()
}

function unReroll() {
    const sel = selIdState.selId
    if (get(doingChat) || !DBState.db.characters[sel]) {
        return
    }
    if (lastCharId !== sel) {
        rerolls = []
        rerollId = -1
    }
    const chat = DBState.db.characters[sel].chats[DBState.db.characters[sel].chatPage]
    const genId = chat.message.at(-1)?.generationInfo?.generationId
    if (genId) {
        const r = PreUnreroll(genId)
        if (r) {
            chat.message[chat.message.length - 1].data = r
            return
        }
    }
    if (rerollId <= 0) {
        return
    }
    if (Array.isArray(rerolls[rerollId - 1])) {
        rerollId -= 1
        replaceTail(safeStructuredClone(rerolls[rerollId]))
    }
}

function pageGreeting(direction: number) {
    const char = currentCharacter()
    const chat = currentChat()
    if (!char || !chat || char.type === 'group') {
        return
    }
    const count = char.alternateGreetings?.length ?? 0
    if (direction > 0) {
        chat.fmIndex = chat.fmIndex >= count - 1 ? -1 : chat.fmIndex + 1
    } else {
        chat.fmIndex = chat.fmIndex === -1 ? count - 1 : chat.fmIndex - 1
    }
}

async function removeMessage(index: number) {
    const sel = selIdState.selId
    const chat = currentChat()
    if (!chat || index < 0 || index >= chat.message.length) {
        return
    }
    const confirmed = DBState.db.askRemoval ? await alertConfirm(language.removeChat) : true
    if (!confirmed) {
        return
    }
    const target = DBState.db.characters[sel].chats[DBState.db.characters[sel].chatPage]
    let msg = target.message
    if (DBState.db.instantRemove) {
        const justOne = await alertConfirm(language.instantRemoveConfirm)
        if (!justOne) {
            msg = msg.slice(0, index)
        } else {
            msg.splice(index, 1)
        }
    } else {
        msg.splice(index, 1)
    }
    target.message = msg
}

function editMessage(index: number, text: string) {
    const chat = currentChat()
    if (!chat || !chat.message[index]) {
        return
    }
    chat.message[index].data = text
}

function newChat() {
    const chara = currentCharacter()
    if (!chara) {
        return
    }
    const len = chara.chats.length
    const chats = chara.chats
    const created = {
        message: [] as Message[],
        note: '',
        name: `New Chat ${len + 1}`,
        localLore: [],
        fmIndex: -1,
        id: v4(),
    }
    chats.unshift(created)
    if (chara.type === 'group') {
        for (const c of chara.characters) {
            created.message.push({
                saying: c,
                role: 'char',
                data: findCharacterbyId(c).firstMessage,
            })
        }
    }
    chara.chats = chats
    changeChatTo(0)
    ReloadGUIPointer.update((v) => v + 1)
}

/** Counts animation frames and timer ticks for a second, so the wrapper can
 *  check that the page keeps running while the webview is off screen. */
async function measureActivity() {
    let frames = 0
    let ticks = 0
    let running = true
    const frame = () => {
        frames++
        if (running) {
            requestAnimationFrame(frame)
        }
    }
    requestAnimationFrame(frame)
    const timer = setInterval(() => {
        ticks++
    }, 50)
    await new Promise((resolve) => setTimeout(resolve, 1000))
    running = false
    clearInterval(timer)
    post({ t: 'diag', frames, ticks, visibility: document.visibilityState })
}

const handlers: Record<string, (cmd: any) => unknown> = {
    hello() {
        pushAppNow(true)
        forceFull = true
        scheduleChat()
        void pushAlert()
    },
    mode(cmd) {
        nativeActive = !!cmd.native
        if (nativeActive) {
            forceFull = true
            scheduleChat()
        }
    },
    async selectChar(cmd) {
        if (typeof cmd.index === 'number' && cmd.index !== selIdState.selId) {
            await changeChar(cmd.index)
        }
    },
    selectChat(cmd) {
        const char = currentCharacter()
        if (char && typeof cmd.index === 'number' && cmd.index >= 0 && cmd.index < char.chats.length) {
            changeChatTo(cmd.index)
        }
    },
    newChat,
    send(cmd) {
        return sendMain(typeof cmd.text === 'string' ? cmd.text : '', false)
    },
    continue() {
        return sendMain('', true)
    },
    stop() {
        abortController?.abort()
    },
    reroll,
    unreroll: unReroll,
    greeting(cmd) {
        pageGreeting(cmd.dir < 0 ? -1 : 1)
    },
    delete(cmd) {
        return removeMessage(cmd.index)
    },
    edit(cmd) {
        if (typeof cmd.text === 'string') {
            editMessage(cmd.index, cmd.text)
        }
    },
    more() {
        windowSize += CHUNK
        scheduleChat()
    },
    alertReply(cmd) {
        alertStore.set({ type: 'none', msg: String(cmd.msg ?? '') })
    },
    openSettings() {
        settingsOpen.set(true)
    },
    diag() {
        return measureActivity()
    },
}

async function handle(cmd: any) {
    const handler = cmd && typeof cmd.c === 'string' ? handlers[cmd.c] : undefined
    if (!handler) {
        return
    }
    try {
        await handler(cmd)
    } catch (error) {
        console.error('[gpui] action failed', cmd.c, error)
        alertError(error)
    }
}

// ---------------------------------------------------------------------------
// Wiring

function readChatDependencies() {
    const db = DBState.db
    if (!db) {
        return
    }
    const char = db.characters?.[selIdState.selId]
    if (!char) {
        return
    }
    void char.name
    void char.image
    void char.firstMessage
    void char.alternateGreetings?.length
    const chat = char.chats?.[char.chatPage]
    if (!chat) {
        return
    }
    void chat.id
    void chat.fmIndex
    void chat.bindedPersona
    const messages = chat.message
    const total = messages?.length ?? 0
    for (let i = Math.max(0, total - windowSize); i < total; i++) {
        const message = messages[i]
        void message?.data
        void message?.role
        void message?.disabled
        void message?.isComment
        void message?.generationInfo?.model
    }
    void db.username
    void db.selectedPersona
    void db.hideAllImages
}

function readAppDependencies() {
    const db = DBState.db
    if (!db) {
        return
    }
    void db.didFirstSetup
    void db.language
    void db.sendWithEnter
    void db.username
    void db.selectedPersona
    void db.colorSchemeName
    void db.colorScheme
    void db.textTheme
    void db.hideAllImages
    for (const char of db.characters ?? []) {
        void char?.name
        void char?.image
        void char?.trashTime
        void char?.lastInteraction
    }
    const char = db.characters?.[selIdState.selId]
    void char?.chatPage
    for (const chat of char?.chats ?? []) {
        void chat?.name
    }
}

function start() {
    w.__risuGpui = { handle }

    let lastGuiPointer: unknown = undefined
    $effect.root(() => {
        $effect(() => {
            readChatDependencies()
            scheduleChat()
        })
        $effect(() => {
            readAppDependencies()
            scheduleApp()
        })
    })

    loadedStore.subscribe(() => {
        scheduleApp()
        scheduleChat()
    })
    CustomGUISettingMenuStore.subscribe(() => scheduleApp())
    settingsOpen.subscribe(() => scheduleApp())
    doingChat.subscribe(() => {
        scheduleApp()
        scheduleChat()
    })
    ReloadGUIPointer.subscribe((value) => {
        if (lastGuiPointer !== undefined && value !== lastGuiPointer) {
            renderCache.clear()
            rerenderAll = true
        }
        lastGuiPointer = value
        scheduleApp()
        scheduleChat()
    })
    ReloadChatPointer.subscribe(() => {
        rerenderAll = true
        scheduleChat()
    })
    alertStore.subscribe(() => {
        void pushAlert()
    })

    post({ t: 'hello' })
}

start()
