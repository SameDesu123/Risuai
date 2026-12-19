<script lang="ts">
    import { CheckIcon, CopyIcon, ExternalLinkIcon } from "@lucide/svelte";
    import { language } from "src/lang";
    import { openURL } from "src/ts/globalApi.svelte";
    import { isTauri } from "src/ts/platform";
    import { externalLinkConfirmStore } from "src/ts/stores.svelte";

    let dialog: HTMLDialogElement | undefined = $state()
    let copied = $state(false)

    const url = $derived(externalLinkConfirmStore.url)
    const hostname = $derived.by(() => {
        try {
            return new URL(url).hostname
        } catch {
            return ''
        }
    })

    // Safari has no closedby, so clicking the backdrop needs a hand there.
    // Same look as the outlined / primary Button component; native buttons are needed for <form method="dialog">, value and autofocus.
    const baseClass = 'px-4 py-2 border rounded-md shadow-xs focus:outline-hidden focus:ring-2 focus:ring-selected transition-colors duration-200'
    const outlinedClass = `${baseClass} bg-transparent hover:bg-bgcolor border-darkborderc text-textcolor2 risu-btn risu-btn-outlined`
    const primaryClass = `${baseClass} bg-darkbutton hover:bg-selected border-darkborderc text-textcolor risu-btn risu-btn-primary`

    const needsLightDismissFallback = typeof HTMLDialogElement !== 'undefined' && !('closedBy' in HTMLDialogElement.prototype)
    let pressedOutside = false

    $effect(() => {
        if(url && dialog && !dialog.open){
            dialog.showModal()
        }
    })

    function isOutside(e: PointerEvent){
        const r = dialog.getBoundingClientRect()
        return e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom
    }

    function onClose(){
        externalLinkConfirmStore.url = ''
        copied = false
    }

    // Runs inside the click itself, so the popup blocker sees a user gesture; the form then closes the dialog.
    function openLink(){
        if(!url){
            return
        }
        if(isTauri){
            openURL(url)
        }
        else{
            // Same isolation the original link had: the opened page gets no handle back to Risuai.
            window.open(url, '_blank', 'noopener,noreferrer')
        }
    }

    async function copyLink(){
        try {
            await navigator.clipboard.writeText(url)
            copied = true
        } catch (error) {
            console.error(error)
        }
    }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<dialog
    bind:this={dialog}
    closedby="any"
    aria-labelledby="external-link-confirm-title"
    class="external-link-confirm m-auto p-4 w-[calc(100%-2rem)] max-w-md bg-darkbg text-textcolor border border-darkborderc rounded-md"
    onclose={onClose}
    onkeydown={(e) => {
        // The page behind a modal is inert, so its shortcuts must not fire either; the app's Escape
        // hotkey would also preventDefault the key and keep the dialog from closing.
        e.stopPropagation()
    }}
    onpointerdown={(e) => {
        if(needsLightDismissFallback){
            pressedOutside = isOutside(e)
        }
    }}
    onpointerup={(e) => {
        if(needsLightDismissFallback && pressedOutside && isOutside(e)){
            dialog.close()
        }
    }}
>
    {#if url}
        <div class="flex flex-col gap-3">
            <h1 id="external-link-confirm-title" class="flex items-center gap-2 m-0 text-lg font-bold text-textcolor">
                <ExternalLinkIcon size={20} />
                {language.externalLinkTitle}
            </h1>
            <p class="m-0 text-sm text-textcolor2">{language.externalLinkDesc}</p>
            {#if hostname}
                <p class="m-0 text-base font-semibold text-textcolor break-all">{hostname}</p>
            {/if}
            <div class="p-2 max-h-40 overflow-y-auto bg-bgcolor border border-darkborderc rounded-md text-sm text-textcolor2 font-mono break-all select-text">
                {url}
            </div>
            <form method="dialog" class="flex flex-wrap gap-2 justify-end">
                <button type="button" class="{outlinedClass} flex items-center gap-1" onclick={copyLink}>
                    {#if copied}
                        <CheckIcon size={16} />
                    {:else}
                        <CopyIcon size={16} />
                    {/if}
                    {language.copy}
                </button>
                <!-- Cancel is the safe choice, so it takes the initial focus -->
                <!-- svelte-ignore a11y_autofocus -->
                <button value="cancel" class={outlinedClass} autofocus>{language.cancel}</button>
                <button value="open" class={primaryClass} onclick={openLink}>{language.externalLinkOpen}</button>
            </form>
        </div>
    {/if}
</dialog>

<style>
    .external-link-confirm:modal {
        /* Keeps scroll gestures in the dialog from scrolling the chat behind it */
        overscroll-behavior: contain;
    }
    .external-link-confirm::backdrop {
        background-color: rgb(0 0 0 / 0.5);
        /* ::backdrop is not a scroll container by default and would ignore overscroll-behavior */
        overflow: hidden;
        overscroll-behavior: contain;
    }
</style>
