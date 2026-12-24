<script lang="ts">
  import { slide } from "svelte/transition";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { serverText as s } from "#lib/i18n/local-servers.ts";
  import { popup } from "#lib/popup.ts";
  import { MAX_COMMAND_BYTES } from "#lib/server-console.ts";
  import { CommandInput } from "#lib/state/command-input.svelte.ts";
  import type { ServerDetails } from "#lib/state/servers-details.svelte.ts";
  import { motionEnabled } from "#lib/state/settings.svelte.ts";
  import { overflowTooltip } from "#lib/tooltip.ts";

  import ServerSuggestions from "./ServerSuggestions.svelte";

  let { details, busy }: { details: ServerDetails; busy: boolean } = $props();
  const id = $props.id();
  const input = new CommandInput(() => details);
  const disabled = $derived(!details.running || details.output.phase === "stopping");
  const sharedDetail = $derived.by(() => {
    const detail = input.visible[0]?.detail;
    if (detail && input.visible.length > 1 && input.visible.every((item) => item.detail === detail))
      return detail;
    return undefined;
  });
  const paper = $derived(details.paper);
  const reveal = $derived({ duration: motionEnabled() ? 190 : 0 });
  const paperLabel = $derived(`${s("paperNotice")} · Ctrl+Shift+Space`);
  const hint = $derived(
    paper.status
      ? s(paper.status)
      : paper.help
        ? s("paperSuggest")
        : [input.help?.usage, sharedDetail].filter(Boolean).join(" "),
  );
  const available = $derived(input.count > 0);
  let width = $state(0);
  let prefixWidth = $state(0);
  let hintWidth = $state(0);
  let scroll = $state(0);
  const offset = $derived(Math.max(0, prefixWidth - scroll));
  const ghost = $derived.by(() => {
    const help = input.help;
    if (!help?.prefix || help.from + help.prefix.length !== details.command.length) return "";
    const label = help.options[input.active]?.label;
    return label?.startsWith(help.prefix) ? label.slice(help.prefix.length) : "";
  });
</script>

{#if details.running || details.output.lines.length}
  <form class="command-row" onsubmit={input.submit}>
    <div class="field" bind:clientWidth={width}>
      <input
        bind:this={input.element}
        value={details.command}
        role="combobox"
        aria-label={s("command")}
        aria-controls={available ? id : undefined}
        aria-haspopup="listbox"
        aria-expanded={available}
        aria-activedescendant={available ? `${id}-${input.active}` : undefined}
        aria-autocomplete="list"
        aria-invalid={input.invalid}
        aria-describedby={input.invalid ? `${id}-error` : hint ? `${id}-hint` : undefined}
        aria-keyshortcuts={paper.session === undefined
          ? "Control+Space"
          : "Control+Space Control+Shift+Space"}
        aria-busy={paper.pending}
        placeholder={s("command")}
        maxlength={2 * MAX_COMMAND_BYTES}
        {disabled}
        autocomplete="off"
        autocapitalize="off"
        spellcheck="false"
        onbeforeinput={input.beforeInput}
        oninput={input.input}
        onpaste={input.paste}
        onkeydown={input.keydown}
        onkeyup={input.keyup}
        onscroll={(event) => (scroll = event.currentTarget.scrollLeft)}
        onpointerup={input.select}
        oncompositionstart={input.composition}
        oncompositionend={input.composition}
        onblur={input.hide}
      >
      <div class="mirror" aria-hidden="true">
        <div style:translate={`${-scroll}px 0`}>
          <span bind:offsetWidth={prefixWidth}
            >{details.command.slice(0, input.help?.from ?? 0)}</span
          ><span>{input.help?.prefix ?? ""}</span>{ghost}
        </div>
        <span class="measure" bind:offsetWidth={hintWidth}>{available ? "" : hint}</span>
      </div>
      {#if available || hint}
        <div
          class="suggestions"
          style:--offset={`${offset}px`}
          style:--width={`${width}px`}
          style:--rows={input.visible.length}
          style:--row-height={`${input.menu.rowHeight}px`}
          style:--footer-height={`${input.menu.footerHeight}px`}
          style:max-height={`${input.menu.maxHeight}px`}
          style:--hint-width={`${hintWidth}px`}
          transition:popup={5}
        >
          {#if available}
            <div
              class="choices"
              style:--active={input.active - input.first}
              {id}
              role="listbox"
              aria-label={s("command")}
              {@attach input.wheel}
            >
              {#each input.visible as candidate, i (candidate.label)}
                {const index = $derived(input.first + i)}
                <div
                  id={`${id}-${index}`}
                  role="option"
                  tabindex="-1"
                  aria-selected={input.active === index}
                  aria-posinset={index + 1}
                  aria-setsize={input.count}
                  {@attach overflowTooltip(candidate.label)}
                  onpointerdown={(event) => event.preventDefault()}
                  onclick={() => input.choose(candidate)}
                  onkeydown={input.keydown}
                >
                  {#if candidate.swatch}
                    <i
                      class="command-swatch"
                      aria-hidden="true"
                      style:background-color={candidate.swatch}
                    ></i>
                  {/if}
                  <span>{candidate.label}</span>
                  {#if candidate.detail && !sharedDetail}
                    <small>{candidate.detail}</small>
                  {/if}
                </div>
              {/each}
            </div>
          {/if}
          <div class="help">
            {#if hint}
              <code id={`${id}-hint`} role="status" {@attach overflowTooltip(hint)}>{hint}</code>
            {/if}
            {#if available}
              <span>{input.active + 1} / {input.count}</span>
              <kbd>↑↓</kbd>
              <kbd>Tab</kbd>
            {/if}
          </div>
        </div>
      {/if}
    </div>
    {#if paper.session !== undefined && !paper.automatic}
      <span hidden id={`${id}-notice`}>{s("paperNotice")}</span>
      <button
        type="button"
        class="pill-button paper"
        transition:slide={{ ...reveal, axis: "x" }}
        disabled={disabled || input.invalid || paper.pending}
        title={paperLabel}
        aria-describedby={`${id}-notice`}
        aria-keyshortcuts="Control+Shift+Space"
        onpointerdown={(event) => event.preventDefault()}
        onclick={input.requestPaper}
      >
        <svg
          width="16"
          height="16"
          viewBox="0 0 16 16"
          fill="none"
          stroke="currentColor"
          stroke-width="1.5"
          stroke-linecap="round"
          stroke-linejoin="round"
          aria-hidden="true"
        >
          <path d="M2 4l4 4-4 4M9 4h5M9 8h4M9 12h3" />
        </svg>
        {s("paperSuggest")}
      </button>
    {/if}
    <button
      class="pill-button"
      disabled={busy ||
        paper.pending ||
        disabled ||
        input.invalid ||
        !details.command.trim() ||
        details.command.trim() === "/"}
      type="submit"
    >
      {t("report.send")}
    </button>
  </form>
  {#if input.invalid}
    <p id={`${id}-error`} role="alert">{t("serverErrors.invalidCommand")}</p>
  {:else if input.issue}
    <p class="reveal" role="status">{s(input.issue)}</p>
  {/if}
{/if}

<ServerSuggestions {details} {busy} />

<style>
  .paper {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    white-space: nowrap;
    color: var(--accent-fg);
  }
  .command-row {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .field {
    position: relative;
    flex: 1;
    min-width: 0;
    font:
      14px / 1.45 "Cascadia Mono",
      Consolas,
      ui-monospace,
      monospace;
    font-variant-ligatures: none;
  }
  .field input {
    width: 100%;
    padding: 8px 11px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--field);
    color: var(--text);
    font: inherit;
    font-variant-ligatures: none;
    caret-color: var(--accent-fg);
  }
  input[aria-invalid="true"] {
    border-color: var(--danger);
  }
  [role="alert"] {
    margin: 0;
    color: var(--danger-text);
    font-size: 13px;
  }
  .mirror {
    position: absolute;
    inset: 9px 12px;
    overflow: hidden;
    white-space: pre;
    color: var(--text-muted);
    pointer-events: none;
    user-select: none;
  }
  .mirror span {
    display: inline-block;
    visibility: hidden;
  }
  .measure {
    font-size: 12px;
    padding-inline: 12px;
  }
  .suggestions {
    --inset: 4px;
    position: absolute;
    z-index: 2;
    inset-inline-start: 0;
    bottom: calc(100% + 6px);
    display: grid;
    align-content: end;
    grid-template-columns: minmax(0, 1fr);
    max-width: 100%;
    min-width: min(100%, 88px);
    width: max-content;
    height: calc(var(--row-height) + 2px);
    transform: translateX(min(var(--offset), max(0px, var(--width) - 100%)));
    transition:
      transform 155ms var(--ease),
      height 135ms var(--ease),
      width 135ms var(--ease);
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--surface-solid);
    font-variant-numeric: tabular-nums;
    box-shadow: 0 6px 20px rgb(0 0 0 / 0.14);
    overflow: hidden;
  }
  :global(:where([data-motion="on"])) .suggestions {
    width: calc(var(--hint-width) + 3px);
  }
  .suggestions:has(.choices) {
    width: min(396px, 63vw + 2px);
    height: calc(var(--rows) * var(--row-height) + var(--footer-height) + 2 * var(--inset) + 2px);
  }
  .choices {
    position: absolute;
    inset: 0 0 var(--footer-height);
    padding: var(--inset);
    isolation: isolate;
    overflow: clip;
  }
  .choices::before {
    content: "";
    position: absolute;
    inset: var(--inset) var(--inset) auto;
    height: var(--row-height);
    z-index: -1;
    border-radius: calc(var(--radius-sm) - 3px);
    background: var(--accent-soft);
    transform: translateY(calc(var(--active) * 100%));
    transition: transform 120ms var(--ease);
  }
  [role="option"],
  .help {
    display: flex;
    align-items: center;
    gap: 9px;
    height: var(--row-height);
    padding: 0 9px;
  }
  [role="option"] {
    border-radius: calc(var(--radius-sm) - 3px);
    cursor: pointer;
  }
  [role="option"][aria-selected="false"]:hover {
    background: var(--field);
  }
  [role="option"][aria-selected="true"] {
    color: var(--accent-fg);
  }
  [role="option"] span,
  small,
  code {
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  small {
    flex: 1;
    min-width: 36px;
    font: inherit;
    font-size: 12px;
    color: var(--text-muted);
  }
  .help {
    font-size: 12px;
    padding-inline: 12px;
    gap: 6px;
    color: var(--text-2);
  }
  .choices + .help {
    position: absolute;
    inset: auto 0 0;
    border-top: 1px solid var(--border);
    height: var(--footer-height);
  }
  code {
    font: inherit;
  }
  .help span {
    margin-inline-start: auto;
  }
  [role="option"][aria-selected="true"] span {
    font-weight: 650;
  }
  kbd {
    border-radius: 5px;
    padding-inline: 5px;
    background: var(--field);
    font: inherit;
  }
</style>
