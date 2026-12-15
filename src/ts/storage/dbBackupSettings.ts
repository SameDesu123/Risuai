export const DEFAULT_DB_BACKUP_COUNT = 20
export const MIN_DB_BACKUP_COUNT = 1
export const MAX_DB_BACKUP_COUNT = 100

export const DEFAULT_DB_BACKUP_INTERVAL_MIN = 0
export const MIN_DB_BACKUP_INTERVAL_MIN = 0
export const MAX_DB_BACKUP_INTERVAL_MIN = 1440

function normalizeIntInRange(value: unknown, fallback: number, min: number, max: number): number {
    // NumberInput stores null when the field is cleared; Number(null) would be 0
    if (value === null || value === undefined || (typeof value === 'string' && value.trim() === '')) {
        return fallback
    }
    const numberValue = typeof value === 'number' ? value : Number(value)
    if (Number.isNaN(numberValue)) {
        return fallback
    }
    return Math.min(max, Math.max(min, Math.floor(numberValue)))
}

export function getDbBackupCount(db: { dbBackupCount?: unknown }): number {
    return normalizeIntInRange(db.dbBackupCount, DEFAULT_DB_BACKUP_COUNT, MIN_DB_BACKUP_COUNT, MAX_DB_BACKUP_COUNT)
}

export function getDbBackupIntervalMin(db: { dbBackupIntervalMin?: unknown }): number {
    return normalizeIntInRange(db.dbBackupIntervalMin, DEFAULT_DB_BACKUP_INTERVAL_MIN, MIN_DB_BACKUP_INTERVAL_MIN, MAX_DB_BACKUP_INTERVAL_MIN)
}

/**
 * How many existing backups a new maximum count would delete.
 */
export function countDbBackupsToDelete(existing: number, keep: number): number {
    return Math.max(0, existing - keep)
}

/**
 * Whether the save loop should write a new internal backup now.
 * A missing or unreadable previous backup, or a clock that went backwards, always allows one.
 */
export function shouldCreateDbBackup(nowMs: number, lastBackupMs: number | null, intervalMin: number): boolean {
    if (intervalMin <= 0) {
        return true
    }
    if (lastBackupMs === null || !Number.isFinite(lastBackupMs)) {
        return true
    }
    if (lastBackupMs > nowMs) {
        return true
    }
    return nowMs - lastBackupMs >= intervalMin * 60_000
}
