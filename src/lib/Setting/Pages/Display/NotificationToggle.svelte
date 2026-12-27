<script lang="ts">
    import { language } from 'src/lang';
    import { alertError } from 'src/ts/alert';
    import { systemPermissions } from 'src/ts/permission';
    import { DBState } from 'src/ts/stores.svelte';
    import Check from 'src/lib/UI/GUI/CheckInput.svelte';
</script>

<div class="flex items-center mt-2">
    <Check
        bind:check={DBState.db.notification}
        name={language.notification}
        onChange={async () => {
            if (DBState.db.notification && !(await systemPermissions.request('notifications'))) {
                alertError(language.permissionDenied);
                DBState.db.notification = false;
            }
        }}
    />
</div>
