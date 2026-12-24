<script module lang="ts">
  const colorClasses: Record<string, string> = {
    red: 'bg-red-700/50',
    green: 'bg-green-700/50',
    blue: 'bg-blue-700/50',
    yellow: 'bg-yellow-700/50',
    indigo: 'bg-indigo-700/50',
    purple: 'bg-purple-700/50',
    pink: 'bg-pink-700/50',
  }
  export const folderColors = [...Object.keys(colorClasses), 'default']
  export const folderColorClass = (color: string) => colorClasses[color] ?? 'bg-darkbg/50'
</script>

<script lang="ts">
  import { untrack } from "svelte";
  import { tooltipRight } from "src/ts/gui/tooltip";

  type AvatarImageSource = string | Promise<string> | (() => string | Promise<string>);

  interface Props {
    rounded: boolean;
    src: AvatarImageSource;
    name: string;
    size?: string;
    onClick?: any;
    bordered?: boolean;
    color?: string;
    backgroundimg?: string|Promise<string>;
    children?: import('svelte').Snippet;
    oncontextmenu?: (event: MouseEvent & {
        currentTarget: EventTarget & HTMLDivElement;
    }) => any
    chaId?: string;
    srcKey?: string;
    onVisible?: () => void | Promise<void>;
    onError?: () => void;
  }

  let {
    rounded,
    src,
    name,
    size = "22",
    onClick = () => {},
    bordered = false,
    color = '',
    backgroundimg = '',
    children,
    oncontextmenu,
    chaId,
    srcKey,
    onVisible,
    onError
  }: Props = $props();

  let avatarRoot: HTMLSpanElement;
  let visible = $state(false);
  let shownSrc = $state('');
  let shownKey: string | undefined;
  let requestedKey: string | undefined;
  let requestedChaId: string | undefined;
  let requestCount = 0;
  let handledVisibleKey: string | undefined;

  $effect(() => {
    if (!avatarRoot) {
      return;
    }

    const isLazySource = untrack(() => typeof src === 'function');
    if (!isLazySource) {
      visible = true;
      return;
    }

    if (visible) {
      return;
    }

    if (typeof IntersectionObserver === 'undefined') {
      visible = true;
      return;
    }

    const observer = new IntersectionObserver((entries) => {
      if (entries.some((entry) => entry.isIntersecting)) {
        visible = true;
        observer.disconnect();
      }
    }, {
      root: avatarRoot.closest('[data-avatar-scroll]'),
      rootMargin: '160px 0px',
      threshold: 0,
    });

    observer.observe(avatarRoot);

    return () => {
      observer.disconnect();
    };
  });

  $effect(() => {
    if (!visible) {
      return;
    }

    const key = srcKey ?? (typeof src === 'function' ? '' : String(src));
    if (handledVisibleKey === key) {
      return;
    }

    const onVisibleHandler = untrack(() => onVisible);
    if (!onVisibleHandler) {
      return;
    }

    handledVisibleKey = key;
    void onVisibleHandler();
  });

  // The image on screen stays until its replacement is ready, so that switching from
  // the original to its thumbnail does not blank the avatar in between.
  $effect(() => {
    const key = srcKey ?? (typeof src === 'function' ? '' : String(src));

    if (!src || src === 'slot' || requestedChaId !== chaId) {
      // this avatar now belongs to someone else: do not keep the previous face
      requestedChaId = chaId;
      requestedKey = undefined;
      requestCount++;
      shownSrc = '';
    }

    if (!src || src === 'slot' || !visible) {
      return;
    }

    if (typeof src === 'function' && requestedKey === key) {
      return;
    }

    requestedKey = key;
    const request = ++requestCount;
    const show = (url: string) => {
      if (request === requestCount) {
        shownSrc = url;
        shownKey = key;
      }
    };
    const source = src;
    Promise.resolve(typeof source === 'function' ? untrack(() => source()) : source).then(show, (error) => {
      console.error(error);
      show('');
    });
  });

  function handleImageError() {
    // an image that is about to be replaced says nothing about the current one
    if (shownKey === requestedKey) {
      onError?.();
    }
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events -->
<span class="flex shrink-0 items-center justify-center avatar"
      bind:this={avatarRoot}
      class:border = {bordered}
      class:border-selected={bordered}
      class:rounded-md={bordered}
      oncontextmenu={oncontextmenu}
      onclick={onClick} use:tooltipRight={name}
      role="button"
      tabindex="0"
      data-char-id={chaId}
>
  {#if src}
    {#if src === "slot"}
      {#await backgroundimg}
      <div
        class="bg-skin-border sidebar-avatar rounded-md bg-top flex items-center justify-center {folderColorClass(color)}"
        style:width={size + "px"}
        style:height={size + "px"}
        style:minWidth={size + "px"}
        class:rounded-md={!rounded} class:rounded-full={rounded}
      ></div>
      {:then resolvedBgImg}
      <div
        class="bg-skin-border sidebar-avatar rounded-md bg-top flex items-center justify-center {folderColorClass(color)}"
        style:width={size + "px"}
        style:height={size + "px"}
        style:minWidth={size + "px"}
        style:background-image={resolvedBgImg ? `url('${resolvedBgImg}')` : undefined}
        style:background-size={resolvedBgImg ? "cover" : undefined}
        style:background-position={resolvedBgImg ? "center" : undefined}
        class:rounded-md={!rounded} class:rounded-full={rounded}
      >
      {#if !resolvedBgImg}
        {@render children?.()}
      {/if}
        </div>
    {/await}
    {:else}
      {#if shownSrc}
        <img
          src={shownSrc}
          onerror={handleImageError}
          draggable="false"
          class="bg-skin-border sidebar-avatar sidebar-avatar-image rounded-md object-cover object-top"
          style:width={size + "px"}
          style:height={size + "px"}
          style:minWidth={size + "px"}
          class:rounded-md={!rounded} class:rounded-full={rounded} 
          alt="avatar"
        />
      {:else}
        <div
          class="bg-skin-border sidebar-avatar rounded-md bg-top"
          style:width={size + "px"}
          style:height={size + "px"}
          style:minWidth={size + "px"}
          class:rounded-md={!rounded} class:rounded-full={rounded}
        ></div>
      {/if}
    {/if}
  {:else}
    <div
      class="bg-skin-border sidebar-avatar rounded-md bg-top"
      style:width={size + "px"}
      style:height={size + "px"}
      style:minWidth={size + "px"}
      class:rounded-md={!rounded} class:rounded-full={rounded} 
></div>
  {/if}
</span>

<style>
  @media (hover: none) and (pointer: coarse) {
    .sidebar-avatar-image {
      pointer-events: none;
      user-select: none;
      -webkit-user-select: none;
      -webkit-user-drag: none;
      -webkit-touch-callout: none;
    }
  }
</style>
