import type { PluginPermissionDecision } from './pluginPermissionDuration'
import { SvelteMap } from 'svelte/reactivity'

export const pluginPermissions = [
    'db', 'dbWrite', 'mainDom', 'fetchLogs', 'replacer', 'provider', 'sendChat', 'embedding', 'inlay',
] as const
export type PluginPermission = typeof pluginPermissions[number]

type PluginScriptHasher = (data: Uint8Array) => Promise<string>

export async function runWithPluginPermission<T>(
    requestPermission: () => Promise<boolean>,
    onAllowed: () => Promise<T>,
    deniedResult: T,
): Promise<T> {
    if (!(await requestPermission())) {
        return deniedResult
    }

    return onAllowed()
}

export function createPluginScriptHashGetter(script: string, hasher: PluginScriptHasher): () => Promise<string> {
    let scriptHash: Promise<string> | undefined

    return () => {
        scriptHash ??= hasher(new TextEncoder().encode(script))
        return scriptHash
    }
}

export function getPluginPermissionKey(scriptHash: string, permission: PluginPermission): string {
    return `${scriptHash}_${permission}`
}

export class PluginPermissionSessionCache {
    private decisions = new SvelteMap<string, PluginPermissionDecision>()
    private listeners = new Map<string, Set<() => void>>()

    get(scriptHash: string, permission: PluginPermission): PluginPermissionDecision | undefined {
        return this.decisions.get(getPluginPermissionKey(scriptHash, permission))
    }

    set(scriptHash: string, permission: PluginPermission, decision: PluginPermissionDecision): void {
        const key = getPluginPermissionKey(scriptHash, permission)
        if (this.decisions.get(key) === decision) return
        this.decisions.set(key, decision)
        this.listeners.get(key)?.forEach(listener => listener())
    }

    onChange(scriptHash: string, permission: PluginPermission, listener: () => void) {
        const key = getPluginPermissionKey(scriptHash, permission)
        const listeners = this.listeners.get(key) ?? new Set<() => void>()
        this.listeners.set(key, listeners)
        listeners.add(listener)
        return () => {
            listeners.delete(listener)
            if (!listeners.size) this.listeners.delete(key)
        }
    }
}
