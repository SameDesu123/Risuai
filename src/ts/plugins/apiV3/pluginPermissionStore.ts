import localforage from 'localforage'
import {
    getPluginPermissionKey,
    pluginPermissions,
    PluginPermissionSessionCache,
    type PluginPermission,
} from './pluginPermissionCache'
import { grantUntil, isActiveGrant, type PermissionDuration, type PluginPermissionDecision } from './pluginPermissionDuration'

export const permissionSessionCache = new PluginPermissionSessionCache()
const permissionForage = localforage.createInstance({
    name: 'plugin_permissions',
    storeName: 'plugin_permissions',
})

// Older versions interpret any truthy value at the legacy key as approval.
// Keep new expirations separate so a downgrade cannot turn them into permanent grants.
const grantKey = (key: string) => 'v2:' + key
const legacyTimeKey = (name: string, permission: PluginPermission) => name + '_' + permission + '_lastGrantTime'

function legacyGrant(permission: PluginPermission, lastGrantTime: unknown) {
    if (permission === 'mainDom' || permission === 'fetchLogs' || permission === 'sendChat') return 'always'
    // Some older API paths saved a grant without a timestamp. Ask again on use.
    return typeof lastGrantTime === 'number' && lastGrantTime > 0 && lastGrantTime <= Date.now()
        ? grantUntil('threeDays', lastGrantTime) : 0
}

function parseGrant(value: unknown) {
    if (value === 'always') return value
    if (typeof value === 'number' && Number.isSafeInteger(value) && value > 0 && value <= 8.64e15) return value
    return undefined
}

async function readGrant(name: string, key: string, permission: PluginPermission) {
    const grant = await permissionForage.getItem(grantKey(key))
    if (grant != null) return parseGrant(grant)
    if (await permissionForage.getItem(key) !== true) return undefined
    return legacyGrant(permission, await permissionForage.getItem(legacyTimeKey(name, permission)))
}

const pending = new Map<string, Promise<boolean>>()

function trackDecision(key: string, work: Promise<boolean>) {
    const result = work.finally(() => {
        if (pending.get(key) === result) pending.delete(key)
    })
    pending.set(key, result)
    return result
}

export type PermissionChange = PermissionDuration | 'revoke'

export async function changePluginPermission(scriptHash: string, permission: PluginPermission, change: PermissionChange) {
    const key = getPluginPermissionKey(scriptHash, permission)
    const previous = pending.get(key)
    const decision = change === 'revoke' ? false : grantUntil(change, Date.now())

    async function save() {
        // Finish any write already in progress before applying the user's edit.
        if (previous) await previous.catch(() => false)
        if (decision === false || decision === 'reload') {
            // Remove the fallback first. The name-based timestamp can belong
            // to another script and cannot grant access on its own.
            await permissionForage.removeItem(key)
            await permissionForage.removeItem(grantKey(key))
        } else {
            await permissionForage.setItem(grantKey(key), decision)
        }
        permissionSessionCache.set(scriptHash, permission, decision)
        return decision !== false
    }

    await trackDecision(key, save())
}

export function requestPluginPermission(
    name: string,
    scriptHash: string,
    permission: PluginPermission,
    prompt: () => Promise<PermissionDuration | false>,
): Promise<boolean> {
    if (!pluginPermissions.includes(permission)) return Promise.resolve(false)
    const key = getPluginPermissionKey(scriptHash, permission)
    const existing = pending.get(key)
    if (existing) return existing
    const cached = permissionSessionCache.get(scriptHash, permission)
    if (cached === false || isActiveGrant(cached)) return Promise.resolve(cached !== false)

    async function decide() {
        const saved = await readGrant(name, key, permission)
        if (pending.get(key) !== result) return false
        if (isActiveGrant(saved)) {
            permissionSessionCache.set(scriptHash, permission, saved)
            return true
        }
        const duration = await prompt()
        if (pending.get(key) !== result) return false
        const decision = duration === false ? false : grantUntil(duration, Date.now())
        if (decision !== false && decision !== 'reload') {
            await permissionForage.setItem(grantKey(key), decision)
            if (pending.get(key) !== result) return false
        }
        permissionSessionCache.set(scriptHash, permission, decision)
        return decision !== false
    }

    const result = trackDecision(key, decide())
    return result
}

// Take one snapshot when opening settings, without populating the runtime cache.
export async function readSavedPluginGrants() {
    const grants = new Map<string, unknown>()
    await permissionForage.iterate<unknown, void>((value, key) => {
        grants.set(key, value)
    })
    return grants
}

export function listPluginPermissions(name: string, scriptHash: string, grants: ReadonlyMap<string, unknown>) {
    const entries: { permission: PluginPermission, decision: PluginPermissionDecision }[] = []
    for (const permission of pluginPermissions) {
        const key = getPluginPermissionKey(scriptHash, permission)
        let decision = permissionSessionCache.get(scriptHash, permission)
        if (decision === undefined) {
            if (grants.has(grantKey(key))) {
                decision = parseGrant(grants.get(grantKey(key)))
            } else if (grants.get(key) === true) {
                decision = legacyGrant(permission, grants.get(legacyTimeKey(name, permission)))
            }
        }
        if (decision !== undefined) entries.push({ permission, decision })
    }
    return entries
}
