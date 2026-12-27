import localforage from 'localforage'
import type { PermissionStore, PermissionSubject } from './broker'

const storage = localforage.createInstance({
    name: 'plugin_permissions',
    storeName: 'plugin_permissions',
})

// Plugin keys have no prefix, because grants made before other kinds existed are stored that way.
const prefixOf = (subject: PermissionSubject) => (subject.kind === 'plugin' ? '' : `${subject.kind}:`)
const grantKey = (subject: PermissionSubject, permission: string) =>
    `${prefixOf(subject)}${subject.id}_${permission}`
const timeKey = (subject: PermissionSubject, permission: string) =>
    `${prefixOf(subject)}${subject.name}_${permission}_lastGrantTime`

/** Grants kept on this device only. They are not part of the save file, backups or sync. */
export const devicePermissionStore: PermissionStore = {
    async grantedAt(subject, permission) {
        if (!(await storage.getItem(grantKey(subject, permission)))) {
            return undefined
        }
        // Older versions stored no time for persistent permissions. 0 makes a timed one ask again.
        return (await storage.getItem<number>(timeKey(subject, permission))) ?? 0
    },
    async grant(subject, permission, at) {
        await storage.setItem(timeKey(subject, permission), at)
        await storage.setItem(grantKey(subject, permission), true)
    },
    async forget(subject, permission) {
        await storage.removeItem(grantKey(subject, permission))
        await storage.removeItem(timeKey(subject, permission))
    },
}
