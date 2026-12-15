import { describe, expect, it } from 'vitest'
import {
    DEFAULT_DB_BACKUP_COUNT,
    DEFAULT_DB_BACKUP_INTERVAL_MIN,
    countDbBackupsToDelete,
    getDbBackupCount,
    getDbBackupIntervalMin,
    shouldCreateDbBackup,
} from './dbBackupSettings'

describe('getDbBackupCount', () => {
    it('uses the default when unset', () => {
        expect(getDbBackupCount({})).toBe(DEFAULT_DB_BACKUP_COUNT)
        expect(DEFAULT_DB_BACKUP_COUNT).toBe(20)
    })

    it('keeps valid counts as integers', () => {
        expect(getDbBackupCount({ dbBackupCount: 5 })).toBe(5)
        expect(getDbBackupCount({ dbBackupCount: 7.9 })).toBe(7)
        expect(getDbBackupCount({ dbBackupCount: '30' })).toBe(30)
    })

    it('clamps counts to 1-100', () => {
        expect(getDbBackupCount({ dbBackupCount: 0 })).toBe(1)
        expect(getDbBackupCount({ dbBackupCount: -5 })).toBe(1)
        expect(getDbBackupCount({ dbBackupCount: 101 })).toBe(100)
        expect(getDbBackupCount({ dbBackupCount: Infinity })).toBe(100)
        expect(getDbBackupCount({ dbBackupCount: -Infinity })).toBe(1)
    })

    it('falls back for empty or non-numeric values', () => {
        expect(getDbBackupCount({ dbBackupCount: null })).toBe(DEFAULT_DB_BACKUP_COUNT)
        expect(getDbBackupCount({ dbBackupCount: '' })).toBe(DEFAULT_DB_BACKUP_COUNT)
        expect(getDbBackupCount({ dbBackupCount: '  ' })).toBe(DEFAULT_DB_BACKUP_COUNT)
        expect(getDbBackupCount({ dbBackupCount: 'abc' })).toBe(DEFAULT_DB_BACKUP_COUNT)
        expect(getDbBackupCount({ dbBackupCount: Number.NaN })).toBe(DEFAULT_DB_BACKUP_COUNT)
    })
})

describe('getDbBackupIntervalMin', () => {
    it('uses the default when unset', () => {
        expect(getDbBackupIntervalMin({})).toBe(DEFAULT_DB_BACKUP_INTERVAL_MIN)
        expect(DEFAULT_DB_BACKUP_INTERVAL_MIN).toBe(0)
    })

    it('keeps valid intervals as integers', () => {
        expect(getDbBackupIntervalMin({ dbBackupIntervalMin: 0 })).toBe(0)
        expect(getDbBackupIntervalMin({ dbBackupIntervalMin: 15 })).toBe(15)
        expect(getDbBackupIntervalMin({ dbBackupIntervalMin: 2.5 })).toBe(2)
        expect(getDbBackupIntervalMin({ dbBackupIntervalMin: '45' })).toBe(45)
    })

    it('clamps intervals to 0-1440', () => {
        expect(getDbBackupIntervalMin({ dbBackupIntervalMin: -1 })).toBe(0)
        expect(getDbBackupIntervalMin({ dbBackupIntervalMin: 5000 })).toBe(1440)
        expect(getDbBackupIntervalMin({ dbBackupIntervalMin: Infinity })).toBe(1440)
    })

    it('falls back for empty or non-numeric values', () => {
        expect(getDbBackupIntervalMin({ dbBackupIntervalMin: null })).toBe(DEFAULT_DB_BACKUP_INTERVAL_MIN)
        expect(getDbBackupIntervalMin({ dbBackupIntervalMin: '' })).toBe(DEFAULT_DB_BACKUP_INTERVAL_MIN)
        expect(getDbBackupIntervalMin({ dbBackupIntervalMin: '  ' })).toBe(DEFAULT_DB_BACKUP_INTERVAL_MIN)
        expect(getDbBackupIntervalMin({ dbBackupIntervalMin: 'abc' })).toBe(DEFAULT_DB_BACKUP_INTERVAL_MIN)
        expect(getDbBackupIntervalMin({ dbBackupIntervalMin: Number.NaN })).toBe(DEFAULT_DB_BACKUP_INTERVAL_MIN)
    })
})

describe('shouldCreateDbBackup', () => {
    const now = 1_700_000_000_000

    it('always backs up when the interval is 0', () => {
        expect(shouldCreateDbBackup(now, now, 0)).toBe(true)
    })

    it('backs up when there is no previous backup', () => {
        expect(shouldCreateDbBackup(now, null, 10)).toBe(true)
        expect(shouldCreateDbBackup(now, Number.NaN, 10)).toBe(true)
    })

    it('waits until the interval has passed', () => {
        expect(shouldCreateDbBackup(now, now - 60_000 + 1, 1)).toBe(false)
        expect(shouldCreateDbBackup(now, now - 60_000, 1)).toBe(true)
        expect(shouldCreateDbBackup(now, now - 10 * 60_000, 10)).toBe(true)
        expect(shouldCreateDbBackup(now, now - 9 * 60_000, 10)).toBe(false)
    })

    it('backs up when the clock went backwards', () => {
        expect(shouldCreateDbBackup(now, now + 1000, 10)).toBe(true)
    })
})

describe('countDbBackupsToDelete', () => {
    it('counts the backups beyond the new maximum', () => {
        expect(countDbBackupsToDelete(20, 5)).toBe(15)
        expect(countDbBackupsToDelete(6, 5)).toBe(1)
    })

    it('deletes nothing when the backups already fit', () => {
        expect(countDbBackupsToDelete(5, 5)).toBe(0)
        expect(countDbBackupsToDelete(3, 20)).toBe(0)
        expect(countDbBackupsToDelete(0, 1)).toBe(0)
    })
})
