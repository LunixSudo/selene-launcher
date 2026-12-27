<script lang="ts">
  import { api, type NameChange, type NameStatus } from "#lib/api.ts";
  import { describeError } from "#lib/errors.ts";
  import { locale, t } from "#lib/i18n/index.svelte.ts";
  import {
    activeAccount,
    cancelSignIn,
    savePlayerName,
    session,
  } from "#lib/state/accounts.svelte.ts";
  import Dialog from "./Dialog.svelte";

  const CHECK_DELAY_MS = 400;
  const NAME_PATTERN = /^[A-Za-z0-9_]{3,16}$/;

  let name = $state("");
  let status = $state<NameStatus | null>(null);
  let change = $state<NameChange | null>(null);
  let saving = $state(false);
  /** Confirm a rename with a second press because the next change has to wait 30 days. */
  let confirming = $state(false);
  let error = $state<string | null>(null);

  const open = $derived(session.naming !== null);
  const creating = $derived(session.naming === "create");
  const valid = $derived(NAME_PATTERN.test(name));
  const blocked = $derived(!creating && change?.allowed === false);
  const changed = $derived(creating || name !== activeAccount()?.name);
  const canSave = $derived(
    !saving &&
      valid &&
      changed &&
      (creating || change?.allowed) &&
      status !== "taken" &&
      status !== "notAllowed",
  );
  let lookupError = $state("");
  let attempt = $state(0);

  $effect(() => {
    if (!open) return;
    name = creating ? "" : (activeAccount()?.name ?? "");
    error = null;
  });

  $effect(() => {
    void attempt;
    change = null;
    lookupError = "";
    if (!open || creating) return;
    let active = true;
    void api.nameChange().then(
      (value) => {
        if (active) change = value;
      },
      (err) => {
        if (active) lookupError = describeError(err);
      },
    );
    return () => {
      active = false;
    };
  });

  $effect(() => {
    const wanted = name;
    status = null;
    confirming = false;
    if (!open || !valid || !changed || (!creating && !change?.allowed)) return;

    let active = true;
    const timer = setTimeout(() => {
      void api.playerNameStatus(wanted).then(
        (value) => {
          if (active) status = value;
        },
        () => {}, // The server checks availability again on submit.
      );
    }, CHECK_DELAY_MS);
    return () => {
      active = false;
      clearTimeout(timer);
    };
  });

  function close(value: boolean) {
    if (!value) {
      if (creating && !saving) void cancelSignIn();
      session.naming = null;
    }
  }

  async function save() {
    if (!canSave) return;
    if (!creating && !confirming) {
      confirming = true;
      return;
    }
    saving = true;
    error = null;
    try {
      await savePlayerName(name);
    } catch (err) {
      error = describeError(err);
    } finally {
      saving = false;
    }
  }

  const nextChange = $derived.by(() => {
    const date = change?.nextChange ? Date.parse(change.nextChange) : Number.NaN;
    return Number.isFinite(date)
      ? new Intl.DateTimeFormat(locale(), { dateStyle: "long" }).format(date)
      : null;
  });
</script>

<Dialog
  bind:open={() => open, close}
  title={t(creating ? "playerName.createTitle" : "playerName.changeTitle")}
  busy={saving}
  onsubmit={save}
>
  <p class="hint">{t(creating ? "playerName.createHint" : "playerName.changeHint")}</p>
  <label class="form-field">
    <span>{t("playerName.label")}</span>
    <input
      bind:value={name}
      oninput={() => (error = null)}
      maxlength="16"
      spellcheck="false"
      autocomplete="off"
      disabled={blocked}
    >
  </label>
  {#if lookupError}
    <p class="error" role="alert">{lookupError}</p>
    <button class="pill-button" type="button" onclick={() => attempt++}>
      {t("account.retry")}
    </button>
  {:else if blocked}
    <p class="hint">
      {nextChange ? t("playerName.cooldown", { date: nextChange }) : t("playerName.blocked")}
    </p>
  {:else if name && !valid}
    <p class="hint">{t("playerName.rules")}</p>
  {:else if status}
    <p class={["status", { ok: status === "available" }]}>{t(`playerName.status.${status}`)}</p>
  {/if}
  {#if confirming}
    <p class="warning" role="alert">{t("playerName.confirm", { name })}</p>
  {/if}
  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}

  {#snippet actions()}
    <button type="button" onclick={() => close(false)}>{t("create.cancel")}</button>
    <button type="submit" class="primary" disabled={!canSave}>
      {t(
        creating
          ? "playerName.create"
          : confirming
            ? "playerName.confirmChange"
            : "playerName.change",
      )}
    </button>
  {/snippet}
</Dialog>

<style>
  .hint,
  .status {
    margin: 0;
    color: var(--text-muted);
    font-size: 13px;
    line-height: 1.5;
  }

  .status {
    color: var(--danger-text);
  }

  .status.ok {
    color: var(--ok);
  }

  .warning {
    margin: 0;
    padding: 10px 12px;
    border-radius: var(--radius-sm);
    background: color-mix(in srgb, #e0a100 16%, transparent);
    font-size: 13px;
    line-height: 1.5;
  }

  .error {
    margin: 0;
    color: var(--danger-text);
    font-size: 13px;
  }
</style>
