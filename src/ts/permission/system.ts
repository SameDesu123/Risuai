import type { PermissionStatus } from './broker'

interface SystemPermissionSource {
    status: () => PermissionStatus | Promise<PermissionStatus>
    /** Lets the browser ask. Only called while the status is `notDetermined`. */
    ask: () => Promise<boolean>
}

const sources = {
    notifications: {
        status: () => {
            if (typeof Notification === 'undefined') {
                return 'restricted'
            }
            return Notification.permission === 'default' ? 'notDetermined' : Notification.permission
        },
        ask: async () => (await Notification.requestPermission()) === 'granted',
    },
    /** Asks the browser not to evict the stored data when disk space runs low. */
    persistentStorage: {
        status: async () => {
            if (!navigator.storage?.persist) {
                return 'restricted'
            }
            return (await navigator.storage.persisted()) ? 'granted' : 'notDetermined'
        },
        ask: () => navigator.storage.persist(),
    },
} satisfies Record<string, SystemPermissionSource>

export type SystemPermission = keyof typeof sources

/**
 * Permissions Risuai itself needs from the browser or OS, which asks and remembers the answer.
 * Has the same `status` and `request` as `permissions.for(subject)`.
 */
export const systemPermissions = {
    status: async (permission: SystemPermission): Promise<PermissionStatus> => sources[permission].status(),

    request: async (permission: SystemPermission): Promise<boolean> => {
        const status = await sources[permission].status()
        return status === 'notDetermined' ? sources[permission].ask() : status === 'granted'
    },
}
