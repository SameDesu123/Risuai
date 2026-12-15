<script lang="ts">
    import { language } from 'src/lang';
    import Button from 'src/lib/UI/GUI/Button.svelte';
    import NumberInput from 'src/lib/UI/GUI/NumberInput.svelte';
    import Help from 'src/lib/Others/Help.svelte';
    import { alertConfirm, alertError } from 'src/ts/alert';
    import { getDbBackups, pruneDbBackups } from 'src/ts/globalApi.svelte';
    import { DBState } from 'src/ts/stores.svelte';
    import {
        MAX_DB_BACKUP_COUNT,
        MIN_DB_BACKUP_COUNT,
        countDbBackupsToDelete,
        getDbBackupCount,
    } from 'src/ts/storage/dbBackupSettings';

    // The input is a draft: a mistyped value must not reach the database (and delete backups) until Apply
    let draft: number = $state(getDbBackupCount(DBState.db));
    let applying = $state(false);

    const current = $derived(getDbBackupCount(DBState.db));
    const target = $derived(getDbBackupCount({ dbBackupCount: draft }));

    // Follow the saved value when it changes elsewhere (Apply, loading another save)
    $effect(() => {
        draft = current;
    });

    async function apply() {
        if (applying) {
            return;
        }
        applying = true;
        try {
            const keep = target;
            const toDelete = countDbBackupsToDelete((await getDbBackups()).length, keep);
            if (toDelete > 0) {
                const confirmed = await alertConfirm(
                    language.dbBackupCountApplyConfirm.replace('{{count}}', toDelete.toString())
                );
                if (!confirmed) {
                    draft = current;
                    return;
                }
            }
            DBState.db.dbBackupCount = keep;
            draft = keep;
            if (toDelete > 0) {
                // Delete right away, so lowering the count frees storage even when new backups cannot be written
                await pruneDbBackups(keep);
            }
        } catch (error) {
            alertError(error);
        } finally {
            applying = false;
        }
    }
</script>

<span class="text-textcolor">
    {language.dbBackupCount}
    <Help key="dbBackupCount"/>
</span>
<div class="flex items-center gap-2 mb-4">
    <NumberInput
        size="sm"
        fullwidth={true}
        className="min-w-0"
        min={MIN_DB_BACKUP_COUNT}
        max={MAX_DB_BACKUP_COUNT}
        bind:value={draft}
    />
    <Button size="sm" className="shrink-0" disabled={applying || target === current} onclick={apply}>
        {language.apply}
    </Button>
</div>
