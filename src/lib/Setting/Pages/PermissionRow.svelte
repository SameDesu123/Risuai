<script lang="ts">
    import { language } from 'src/lang'
    import type { PluginPermission } from 'src/ts/plugins/apiV3/pluginPermissionCache'
    import { isActiveGrant, permissionDurations, type PluginPermissionDecision } from 'src/ts/plugins/apiV3/pluginPermissionDuration'
    import { changePluginPermission, unsavedPermissionChange, type PermissionChange } from 'src/ts/plugins/apiV3/pluginPermissionStore'
    import Button from 'src/lib/UI/GUI/Button.svelte'

    let { hash, permission, decision }: {
        hash: string
        permission: PluginPermission
        decision: PluginPermissionDecision
    } = $props()
    const labels = language.pluginPermissions
    const id = $props.id()
    let now = $state(Date.now())
    let active = $derived(isActiveGrant(decision, now))
    const unsaved = $derived(unsavedPermissionChange(hash, permission))
    const canRevoke = $derived(active || unsaved === 'revoke')
    let select: HTMLSelectElement
    let revokeButton = $state<HTMLButtonElement>()
    let choice = $state<PermissionChange | ''>('')
    let saving = $state(false)
    let failed = $state(false)

    function reset() {
        const trigger = choice === 'revoke' ? revokeButton : select
        failed = false
        choice = ''
        trigger?.focus()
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

    $effect(() => {
        if (!saving && !canRevoke && choice === 'revoke') choice = ''
    })

    // Only schedule a display update while settings are open. Long grants
    // can exceed the browser's maximum setTimeout delay.
    $effect(() => {
        if (typeof decision !== 'number' || decision <= now) return
        const timer = setTimeout(() => now = Date.now(), Math.min(decision - Date.now(), 2_147_483_647))
        return () => clearTimeout(timer)
    })
</script>

<div data-risu-permission-prompt class="grid grid-cols-1 gap-x-3 gap-y-0.5 border-t border-darkborderc py-3 text-sm @md:grid-cols-[minmax(0,1fr)_auto]">
    <dt>{labels.names[permission]}</dt>
    <dd class="text-xs text-textcolor2 @md:col-start-1">
        <span id={id + '-status'} aria-live="polite">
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
    </dd>
    <dd class="mt-1.5 flex min-w-0 items-stretch gap-2 @md:col-start-2 @md:row-span-2 @md:row-start-1 @md:mt-0 @md:self-center">
        <select
            bind:this={select}
            value={choice === 'revoke' ? '' : choice}
            aria-label={labels.duration + ' · ' + labels.names[permission]}
            aria-describedby={choice && choice !== 'revoke' ? id + '-status ' + id + '-hint' : id + '-status'}
            disabled={saving}
            onchange={() => {
                choice = select.value as PermissionChange
                failed = false
            }}
            class="min-w-0 max-w-full rounded-control border border-darkborderc bg-darkbg px-2 py-1.5 text-xs text-textcolor hover:border-borderc focus:outline-2 focus:outline-selected"
        >
            <option value="" disabled>{labels.change}</option>
            <optgroup label={labels.duration}>
                {#each permissionDurations as duration}
                    <option value={duration}>{labels.durations[duration]}</option>
                {/each}
            </optgroup>
        </select>
        {#if canRevoke}
            <button
                type="button"
                bind:this={revokeButton}
                disabled={saving}
                aria-label={labels.revokeAction + ' · ' + labels.names[permission]}
                aria-expanded={choice === 'revoke'}
                aria-describedby={choice === 'revoke' ? id + '-hint' : id + '-status'}
                onclick={() => {
                    failed = false
                    choice = choice === 'revoke' ? '' : 'revoke'
                }}
                class="shrink-0 rounded-control border border-draculared/70 px-3 py-1.5 text-xs font-medium text-draculared transition-colors hover:bg-draculared hover:text-darkbg focus-visible:outline-2 focus-visible:outline-draculared disabled:opacity-50"
            >
                {labels.revokeAction}
            </button>
        {/if}
    </dd>
    {#if choice}
        <dd class="col-span-full mt-2 flex w-full flex-wrap items-center justify-end gap-2 rounded-md bg-darkbg p-3">
            <p id={id + '-hint'} class="min-w-0 grow basis-60 text-xs text-textcolor2">
                {choice === 'revoke' ? labels.revokeHint : labels.durationHint}
            </p>
            <div class="flex flex-wrap justify-end gap-2">
                <Button size="sm" styled="outlined" disabled={saving} onclick={reset}>{language.cancel}</Button>
                <Button size="sm" styled={choice === 'revoke' ? 'danger' : 'primary'} disabled={saving} onclick={apply}>
                    {choice === 'revoke' ? labels.revoke : language.apply}
                </Button>
            </div>
            {#if failed && choice !== 'revoke'}
                <p role="alert" class="w-full text-sm text-draculared">{labels.saveError}</p>
            {/if}
        </dd>
    {/if}
    {#if unsaved === 'revoke' || (unsaved === 'grant' && active)}
        <dd role="alert" class="col-span-full text-sm text-draculared">
            {unsaved === 'revoke' ? labels.revokeSaveError : labels.grantSaveError}
        </dd>
    {/if}
</div>
