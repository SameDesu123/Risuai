<script lang="ts">
    import { BanIcon, BookIcon, FlagIcon, ImageIcon, PaperclipIcon, SmileIcon, TrashIcon } from "@lucide/svelte";
    import { language } from "src/lang";
    import { alertConfirm, alertInput, alertNormal } from "src/ts/alert";
    import { hubURL, type hubType, downloadRisuHub, getRealmInfo } from "src/ts/characterCards";
    
    import { DBState } from 'src/ts/stores.svelte';
    import RealmLicense from "./RealmLicense.svelte";
    import MultiLangDisplay from "../GUI/MultiLangDisplay.svelte";
    import { tooltip } from "src/ts/gui/tooltip";
    import { addBlockedRealmCreator } from "src/ts/realmBlocking";

    interface Props {
        openedData: hubType;
        onBlock?: (creatorId: string) => void;
    }

    let { openedData = $bindable(), onBlock = () => {} }: Props = $props();

</script>


<!-- svelte-ignore a11y_click_events_have_key_events -->
<div class="top-0 left-0 z-50 fixed w-full h-full sm:p-6 bg-black/50 flex justify-center items-center text-textcolor" role="button" tabindex="0" onclick={() => {
    openedData = null
}}>
    <!-- Full screen on phones; on wider screens the card floats with larger corners and an outline -->
    <div class="max-w-full w-2xl max-h-full bg-darkbg rounded-md sm:rounded-2xl sm:border sm:border-darkborderc sm:shadow-2xl flex flex-col overflow-hidden">
        <div class="flex flex-col min-h-0 overflow-y-auto overflow-x-hidden">
            <!-- Header: the thumbnail and title sit on a blurred copy of the character image -->
            <div class="relative">
                <div class="absolute inset-0 overflow-hidden" aria-hidden="true">
                    {#if DBState.db.hideAllImages}
                        <div class="w-full h-full bg-linear-to-br from-selected/60 to-darkbutton"></div>
                    {:else}
                        <img class="w-full h-full object-cover scale-125 blur-2xl opacity-70" alt="" src={`${hubURL}/resource/` + openedData.img}>
                    {/if}
                    <div class="absolute inset-0 bg-linear-to-b from-darkbg/0 via-darkbg/50 to-darkbg"></div>
                </div>
                <div class="relative flex items-end gap-4 px-6 pt-16">
                    {#if DBState.db.hideAllImages}
                        <div class="h-32 w-32 shrink-0 rounded-md bg-darkbutton flex items-center justify-center text-textcolor2 shadow-lg ring-1 ring-textcolor/10">
                            <span class="text-4xl">?</span>
                        </div>
                    {:else}
                        <img class="h-32 w-32 shrink-0 rounded-md object-top object-cover shadow-lg ring-1 ring-textcolor/10" alt={openedData.name} src={`${hubURL}/resource/` + openedData.img}>
                    {/if}
                    <div class="flex flex-col min-w-0 pb-1">
                        <h1 class="text-2xl font-bold max-w-full overflow-hidden whitespace-nowrap text-ellipsis">{openedData.name}</h1>
                        {#if openedData.authorname}
                            <span class="text-textcolor2 truncate">Made by {openedData.authorname}</span>
                        {/if}
                        {#if openedData.original}
                            <button class="text-blue-400 text-start w-fit" onclick={() => {
                                const original = openedData.original
                                openedData = null
                                getRealmInfo(original)
                            }}>Forked</button>
                        {/if}
                    </div>
                </div>
            </div>

            <div class="flex flex-col px-6 pt-3 pb-4 min-w-0">
                <!-- Tags, then popularity and contents; on narrow screens the two parts take a line each -->
                <div class="flex flex-col sm:flex-row sm:items-center gap-x-3 gap-y-1 text-sm">
                    {#if openedData.tags.length > 0}
                        <div class="flex flex-wrap gap-x-3 gap-y-1">
                            {#each openedData.tags as tag}
                                <span class="text-blue-400">{tag}</span>
                            {/each}
                        </div>
                        <div class="hidden sm:block border-l border-l-selected h-4 shrink-0"></div>
                    {/if}
                    <div class="flex items-center gap-3 shrink-0">
                        <span class="text-textcolor2" use:tooltip={language.popularityLevelDesc}>
                            {language.popularityLevel.replace('{}', openedData.download.toString())}
                        </span>
                        {#if openedData.hasEmotion || openedData.hasAsset || openedData.hasLore}
                            <div class="border-l border-l-selected h-4"></div>
                        {/if}
                        {#if openedData.hasEmotion}
                            <button class="text-textcolor2 hover:text-green-500 transition-colors" onclick={((e) => {
                                alertNormal("This character includes emotion images")
                            })}><SmileIcon size={20} /></button>
                        {/if}
                        {#if openedData.hasAsset}
                            <button class="text-textcolor2 hover:text-green-500 transition-colors" onclick={((e) => {
                                alertNormal("This character includes additional Assets")
                            })}><ImageIcon size={20} /></button>
                        {/if}
                        {#if openedData.hasLore}
                            <button class="text-textcolor2 hover:text-green-500 transition-colors" onclick={((e) => {
                                alertNormal("This character includes lorebook")
                            })}><BookIcon size={20} /></button>
                        {/if}
                    </div>
                </div>

                <div class="mt-3 min-w-0">
                    <MultiLangDisplay value={openedData.desc} markdown={true} />
                </div>
                <RealmLicense license={openedData.license}/>
            </div>
        </div>

        <div class="flex flex-row-reverse gap-2 px-6 py-4 border-t border-darkborderc shrink-0">
            {#if openedData.creator && (DBState.db.account?.token?.split('-') ?? [])[1] !== openedData.creator}
                <button class="text-textcolor2 hover:text-red-500" use:tooltip={language.blockRealmCreator} onclick={async (e) => {
                    e.stopPropagation()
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
                }}>
                    <BanIcon />
                </button>
            {/if}
            <button class="text-textcolor2 hover:text-red-500" onclick={(async (e) => {
                e.stopPropagation()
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
            })}>
                <FlagIcon />
            </button>
            {#if (DBState.db.account?.token?.split('-') ?? [])[1] === openedData.creator}
                <button class="text-textcolor2 hover:text-red-500" onclick={(async (e) => {
                    e.stopPropagation()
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
                })}>
                    <TrashIcon />
                </button>
            {/if}
            <button class="text-textcolor2 hover:text-green-500" onclick={(async (e) => {
                e.stopPropagation()
                await navigator.clipboard.writeText(`https://realm.risuai.net/character/${openedData.id}`)
                alertNormal(language.clipboardSuccess)
            })}>
                <PaperclipIcon />
            </button>
            <button class="bg-selected hover:ring-3 grow p-2 font-bold rounded-md mr-2" onclick={() => {
                downloadRisuHub(openedData.id, { creator: openedData.creator })
                openedData = null
            }}>
                Chat
            </button>
            
        </div>
    </div>
</div>
