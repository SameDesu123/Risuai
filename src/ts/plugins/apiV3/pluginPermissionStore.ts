import localforage from 'localforage'
import {
    getPluginPermissionKey,
    pluginPermissions,
    PluginPermissionSessionCache,
    type PluginPermission,
} from './pluginPermissionCache'

export const permissionSessionCache = new PluginPermissionSessionCache()
export const permissionForage = localforage.createInstance({
    name: 'plugin_permissions',
    storeName: 'plugin_permissions',
})

// Read once when opening settings. The same store also contains numeric timestamps
// keyed by plugin name, which cannot identify the script that received the grant.
export async function readSavedPluginGrants() {
    const grants = new Set<string>()
    await permissionForage.iterate<unknown, void>((value, key) => {
        if (value === true) grants.add(key)
    })
    return grants
}

export function listPluginPermissions(scriptHash: string, grants: ReadonlySet<string>) {
    const entries: { permission: PluginPermission, status: 'allowed' | 'denied' | 'saved' }[] = []
    for (const permission of pluginPermissions) {
        const decision = permissionSessionCache.get(scriptHash, permission)
        if (decision !== undefined) {
            entries.push({ permission, status: decision ? 'allowed' : 'denied' })
        } else if (grants.has(getPluginPermissionKey(scriptHash, permission))) {
            // Some API calls require reconfirmation even with a saved grant.
            entries.push({ permission, status: 'saved' })
        }
    }
    return entries
}
