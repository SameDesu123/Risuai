<script lang="ts">
    import { BanIcon, BookIcon, ChevronUpIcon, FlagIcon, ImageIcon, PaperclipIcon, SmileIcon, TrashIcon, XIcon } from "@lucide/svelte";
    import { language } from "src/lang";
    import { alertConfirm, alertInput, alertNormal } from "src/ts/alert";
    import { hubURL, type hubType, downloadRisuHub, getRealmInfo } from "src/ts/characterCards";

    import { DBState, alertStore } from 'src/ts/stores.svelte';
    import RealmLicense from "./RealmLicense.svelte";
    import MultiLangDisplay from "../GUI/MultiLangDisplay.svelte";
    import { tooltip } from "src/ts/gui/tooltip";
    import { addBlockedRealmCreator } from "src/ts/realmBlocking";

    interface Props {
        openedData: hubType;
        onBlock?: (creatorId: string) => void;
    }

    let { openedData = $bindable(), onBlock = () => {} }: Props = $props();

    const titleId = $props.id()
    const imageURL = $derived(`${hubURL}/resource/` + openedData.img)
    const isOwnCharacter = $derived((DBState.db.account?.token?.split('-') ?? [])[1] === openedData.creator)
    const hasContents = $derived(openedData.hasEmotion || openedData.hasAsset || openedData.hasLore)

    // Long tag lists start folded behind a "+N" button. A list only one tag over
    // the limit is shown whole, since the button would take that tag's place anyway.
    // Keyed by id so the next character opened here starts folded again.
    const TAG_PREVIEW_COUNT = 6
    let tagsExpandedFor = $state<string | null>(null)
    const tagsFoldable = $derived(openedData.tags.length > TAG_PREVIEW_COUNT + 1)
    const tagsExpanded = $derived(tagsExpandedFor === openedData.id)
    const visibleTags = $derived(tagsFoldable && !tagsExpanded ? openedData.tags.slice(0, TAG_PREVIEW_COUNT) : openedData.tags)

    // Close only when a press both starts and ends on the backdrop, so selecting
    // text inside the card and releasing outside it does not close the popup
    let pressStartedOnBackdrop = false

    function close(){
        openedData = null
    }

    async function blockCreator(){
        const creatorId = openedData.creator
        if(!creatorId){
            return
        }
        const creatorName = openedData.authorname ?? openedData.creatorName ?? creatorId
        const conf = await alertConfirm(language.blockRealmCreatorConfirm.replace('{{creator}}', creatorName))
        if(!conf){
            return
        }
        DBState.db.blockedRealmCreators = addBlockedRealmCreator(
            DBState.db.blockedRealmCreators,
            { id: creatorId, name: creatorName },
        )
        onBlock(creatorId)
        openedData = null
        alertNormal(language.realmCreatorBlockedSuccess)
    }

    async function reportCharacter(){
        const conf = await alertConfirm('Report this character?')
        if(conf){
            const report = await alertInput('Write a report text that would be sent to the admin (for copywrite issues, use email)')
            const da = await fetch(hubURL + '/hub/report', {
                method: "POST",
                body: JSON.stringify({
                    id: openedData.id,
                    report: report
                })
            })
            alertNormal(await da.text())
        }
    }

    async function removeCharacter(){
        const conf = await alertConfirm('Do you want to remove this character from Realm?')
        if(conf){
            const da = await fetch(hubURL + '/hub/remove', {
                method: "POST",
                body: JSON.stringify({
                    id: openedData.id,
                    token: DBState.db.account?.token
                })
            })
            alertNormal(await da.text())
        }
    }

    async function copyLink(){
        await navigator.clipboard.writeText(`https://realm.risuai.net/character/${openedData.id}`)
        alertNormal(language.clipboardSuccess)
    }
</script>

<svelte:window onkeydown={(e) => {
    // An open alert (such as the report prompt) handles its own keys
    if(e.key === 'Escape' && $alertStore.type === 'none'){
        close()
    }
}} />

<!-- Phones: a sheet attached to the bottom edge. Wider screens: a card floating in the middle. -->
<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div
    class="realm-backdrop fixed top-0 left-0 z-50 w-full h-full pt-10 sm:p-6 bg-black/50 flex justify-center items-end sm:items-center text-textcolor"
    onpointerdown={(e) => {
        pressStartedOnBackdrop = e.target === e.currentTarget
    }}
    onclick={(e) => {
        if(pressStartedOnBackdrop && e.target === e.currentTarget){
            close()
        }
    }}
>
    <div
        class="realm-card relative w-full sm:w-2xl max-w-full max-h-full bg-darkbg rounded-t-2xl sm:rounded-2xl border-t sm:border border-darkborderc shadow-2xl flex flex-col overflow-hidden"
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
    >
        <button
            class="absolute top-3 right-3 z-10 size-11 sm:size-9 grid place-items-center rounded-full bg-black/35 text-white/90 backdrop-blur-sm hover:bg-black/55 transition-colors"
            aria-label="Close"
            onclick={close}
        >
            <XIcon size={18} />
        </button>

        <div class="flex flex-col min-h-0 overflow-y-auto overflow-x-hidden overscroll-contain">
            <!-- Header: the thumbnail and title sit on a blurred copy of the character image -->
            <div class="relative">
                <div class="absolute inset-0 overflow-hidden" aria-hidden="true">
                    {#if DBState.db.hideAllImages}
                        <div class="w-full h-full bg-linear-to-br from-selected/60 to-darkbutton"></div>
                    {:else}
                        <img class="w-full h-full object-cover scale-125 blur-2xl saturate-150 opacity-80" alt="" src={imageURL}>
                    {/if}
                    <div class="absolute inset-0 bg-linear-to-b from-darkbg/10 via-darkbg/55 to-darkbg"></div>
                </div>
                <div class="relative flex items-end gap-4 px-5 sm:px-6 pt-14 sm:pt-16">
                    {#if DBState.db.hideAllImages}
                        <div class="size-28 sm:size-32 shrink-0 rounded-xl bg-darkbutton flex items-center justify-center text-textcolor2 shadow-xl ring-1 ring-white/10">
                            <span class="text-4xl">?</span>
                        </div>
                    {:else}
                        <img class="size-28 sm:size-32 shrink-0 rounded-xl object-top object-cover shadow-xl ring-1 ring-white/10" alt={openedData.name} src={imageURL}>
                    {/if}
                    <div class="flex flex-col min-w-0 pb-1">
                        <h1 id={titleId} class="text-xl sm:text-2xl font-bold leading-tight text-balance break-keep wrap-break-word">{openedData.name}</h1>
                        {#if openedData.authorname}
                            <span class="mt-1 text-sm text-textcolor2 wrap-break-word">Made by {openedData.authorname}</span>
                        {/if}
                        {#if openedData.original}
                            <button class="mt-0.5 text-sm text-blue-400 hover:underline text-start w-fit" onclick={() => {
                                const original = openedData.original
                                openedData = null
                                getRealmInfo(original)
                            }}>Forked</button>
                        {/if}
                    </div>
                </div>
            </div>

            <div class="flex flex-col px-5 sm:px-6 pt-3 pb-5 min-w-0">
                <!-- Tags on a line of their own, so any number of them wraps without pushing the stats around -->
                <div class="flex flex-col gap-y-1.5 text-sm min-w-0">
                    {#if openedData.tags.length > 0}
                        <div class="flex flex-wrap gap-x-3 gap-y-1 min-w-0">
                            {#each visibleTags as tag}
                                <!-- A tag with no hyphen to break at still wraps instead of running off the card -->
                                <span class="text-blue-400 min-w-0 wrap-anywhere">{tag}</span>
                            {/each}
                            {#if tagsFoldable}
                                <!-- One button for both states keeps keyboard focus in place; the ::after box widens the touch area without reaching the stats row below -->
                                <button
                                    class="relative self-center flex items-center h-5 px-1.5 rounded-md bg-textcolor/10 text-xs font-semibold text-textcolor2 hover:bg-textcolor/15 hover:text-textcolor transition-colors after:absolute after:-inset-x-1.5 after:-inset-y-1"
                                    aria-expanded={tagsExpanded}
                                    aria-label={tagsExpanded ? 'Show fewer tags' : `Show ${openedData.tags.length - TAG_PREVIEW_COUNT} more tags`}
                                    onclick={() => { tagsExpandedFor = tagsExpanded ? null : openedData.id }}
                                >
                                    {#if tagsExpanded}
                                        <ChevronUpIcon size={14} />
                                    {:else}
                                        +{openedData.tags.length - TAG_PREVIEW_COUNT}
                                    {/if}
                                </button>
                            {/if}
                        </div>
                    {/if}
                    <div class="flex items-center gap-2">
                        <span class="text-textcolor2" use:tooltip={language.popularityLevelDesc}>
                            {language.popularityLevel.replace('{}', openedData.download.toString())}
                        </span>
                        {#if hasContents}
                            <div class="border-l border-l-selected h-4 mx-1"></div>
                        {/if}
                        {#if openedData.hasEmotion}
                            <button class="p-1 rounded-md text-textcolor2 hover:text-green-500 hover:bg-textcolor/5 transition-colors" aria-label="Emotion images" onclick={() => {
                                alertNormal("This character includes emotion images")
                            }}><SmileIcon size={18} /></button>
                        {/if}
                        {#if openedData.hasAsset}
                            <button class="p-1 rounded-md text-textcolor2 hover:text-green-500 hover:bg-textcolor/5 transition-colors" aria-label="Additional assets" onclick={() => {
                                alertNormal("This character includes additional Assets")
                            }}><ImageIcon size={18} /></button>
                        {/if}
                        {#if openedData.hasLore}
                            <button class="p-1 rounded-md text-textcolor2 hover:text-green-500 hover:bg-textcolor/5 transition-colors" aria-label="Lorebook" onclick={() => {
                                alertNormal("This character includes lorebook")
                            }}><BookIcon size={18} /></button>
                        {/if}
                    </div>
                </div>

                <div class="mt-4 min-w-0">
                    <MultiLangDisplay value={openedData.desc} markdown={true} />
                </div>
                <RealmLicense license={openedData.license}/>
            </div>
        </div>

        <!-- Actions stay in reach while the description scrolls; the bottom padding clears the home indicator -->
        <div class="flex items-center gap-1 px-4 sm:px-6 pt-3 pb-[max(0.75rem,env(safe-area-inset-bottom))] border-t border-darkborderc shrink-0">
            <button class="grow h-11 mr-2 rounded-xl bg-selected font-bold hover:brightness-110 active:brightness-95 transition" onclick={() => {
                downloadRisuHub(openedData.id, { creator: openedData.creator })
                openedData = null
            }}>
                Chat
            </button>
            <button class="size-11 sm:size-10 grid place-items-center rounded-xl text-textcolor2 hover:text-green-500 hover:bg-textcolor/5 transition-colors" aria-label="Copy link" use:tooltip={'Copy link'} onclick={copyLink}>
                <PaperclipIcon size={20} />
            </button>
            {#if isOwnCharacter}
                <button class="size-11 sm:size-10 grid place-items-center rounded-xl text-textcolor2 hover:text-red-500 hover:bg-textcolor/5 transition-colors" aria-label="Remove from Realm" use:tooltip={'Remove from Realm'} onclick={removeCharacter}>
                    <TrashIcon size={20} />
                </button>
            {/if}
            <button class="size-11 sm:size-10 grid place-items-center rounded-xl text-textcolor2 hover:text-red-500 hover:bg-textcolor/5 transition-colors" aria-label="Report" use:tooltip={'Report'} onclick={reportCharacter}>
                <FlagIcon size={20} />
            </button>
            {#if openedData.creator && !isOwnCharacter}
                <button class="size-11 sm:size-10 grid place-items-center rounded-xl text-textcolor2 hover:text-red-500 hover:bg-textcolor/5 transition-colors" aria-label={language.blockRealmCreator} use:tooltip={language.blockRealmCreator} onclick={blockCreator}>
                    <BanIcon size={20} />
                </button>
            {/if}
        </div>
    </div>
</div>

<style>
    /* Motion is opt-in: with reduced motion the popup simply appears */
    @media (prefers-reduced-motion: no-preference) {
        .realm-backdrop {
            animation: realm-fade-in 200ms ease-out;
        }
        .realm-card {
            animation: realm-sheet-in 280ms cubic-bezier(0.2, 0.8, 0.2, 1);
        }
    }
    @media (prefers-reduced-motion: no-preference) and (min-width: 40rem) {
        .realm-card {
            animation: realm-pop-in 200ms ease-out;
        }
    }
    @keyframes realm-fade-in {
        from { opacity: 0; }
    }
    @keyframes realm-sheet-in {
        from { translate: 0 100%; }
    }
    @keyframes realm-pop-in {
        from { opacity: 0; scale: 0.96; }
    }
</style>
