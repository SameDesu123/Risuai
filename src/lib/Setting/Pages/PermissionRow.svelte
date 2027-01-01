<script lang="ts">
    import { language } from 'src/lang'
    import type { PluginPermission } from 'src/ts/plugins/apiV3/pluginPermissionCache'
    import { isActiveGrant, permissionDurations, type PluginPermissionDecision } from 'src/ts/plugins/apiV3/pluginPermissionDuration'
    import { changePluginPermission, type PermissionChange } from 'src/ts/plugins/apiV3/pluginPermissionStore'
    import Button from 'src/lib/UI/GUI/Button.svelte'

    let { hash, permission, decision }: {
        hash: string
        permission: PluginPermission
        decision: PluginPermissionDecision
    } = $props()
    const labels = language.pluginPermissions
    const id = $props.id()
    let now = $state(Date.now())
    let select: HTMLSelectElement
    let choice = $state<PermissionChange | ''>('')
    let saving = $state(false)
    let failed = $state(false)

    function reset() {
        failed = false
        choice = ''
        select.focus()
    }

    async function apply() {
        if (saving || !choice) return
        saving = true
        failed = false
        try {
            await changePluginPermission(hash, permission, choice)
            choice = ''
        } catch {
            failed = true
        } finally {
            saving = false
        }
    }

    // Only schedule a display update while settings are open. Long grants
    // can exceed the browser's maximum setTimeout delay.
    $effect(() => {
        if (typeof decision !== 'number' || decision <= now) return
        const timer = setTimeout(() => now = Date.now(), Math.min(decision - Date.now(), 2_147_483_647))
        return () => clearTimeout(timer)
    })
</script>

<div data-risu-permission-prompt class="flex flex-wrap items-center justify-between gap-x-3 gap-y-2 border-t border-darkborderc py-2 text-sm">
    <dt id={id}>{labels.names[permission]}</dt>
    <dd class="flex max-w-full flex-wrap items-center gap-2">
        <span id={id + '-status'} class="text-xs text-textcolor2" aria-live="polite">
            {#if decision === false}
                {labels.denied}
            {:else if decision === 'reload'}
                {labels.untilReload}
            {:else if decision === 'always'}
                {labels.allowed}
            {:else if decision <= now}
                {labels.expired}
            {:else}
                {labels.until.replace('{}', new Date(decision).toLocaleString())}
            {/if}
        </span>
        <select
            bind:this={select}
            value={choice}
            aria-labelledby={id}
            aria-describedby={choice ? id + '-status ' + id + '-hint' : id + '-status'}
            disabled={saving}
            onchange={() => {
                choice = select.value as PermissionChange
                failed = false
            }}
            class="max-w-full rounded-control border border-darkborderc bg-darkbg px-2 py-1.5 text-xs text-textcolor hover:border-borderc focus:outline-2 focus:outline-selected"
        >
            <option value="" disabled>{labels.change}</option>
            <optgroup label={labels.duration}>
                {#each permissionDurations as duration}
                    <option value={duration}>{labels.durations[duration]}</option>
                {/each}
            </optgroup>
            {#if isActiveGrant(decision, now) || choice === 'revoke'}
                <option value="revoke">{labels.revoke}</option>
            {/if}
        </select>
    </dd>
    {#if choice}
        <dd class="flex w-full flex-wrap items-center justify-end gap-2 rounded-md bg-darkbg p-3">
            <p id={id + '-hint'} class="min-w-0 grow basis-60 text-xs text-textcolor2">
                {choice === 'revoke' ? labels.revokeHint : labels.durationHint}
            </p>
            <div class="flex flex-wrap justify-end gap-2">
                <Button size="sm" styled="outlined" disabled={saving} onclick={reset}>{language.cancel}</Button>
                <Button size="sm" styled={choice === 'revoke' ? 'danger' : 'primary'} disabled={saving} onclick={apply}>
                    {choice === 'revoke' ? labels.revoke : language.apply}
                </Button>
            </div>
            {#if failed}
                <p role="alert" class="w-full text-sm text-draculared">{labels.saveError}</p>
            {/if}
        </dd>
    {/if}
</div>
