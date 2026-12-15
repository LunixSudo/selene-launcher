<script lang="ts">
  import BackLink from "#lib/components/BackLink.svelte";
  import { t } from "#lib/i18n/index.svelte.ts";
</script>

<section class="page">
  <header>
    <BackLink />
    <h1 class="page-title">{t("social.friends")}</h1>
  </header>
  <div class="panel">
    <h2>Selene ID</h2>
    <p>{t("social.requires")} {t("social.account")}</p>
    <button class="pill-button" type="button" disabled>{t("social.add")}</button>
  </div>
  <section class="panel" id="invitations" tabindex="-1">
    <h2>{t("social.invitations")}</h2>
    <p>{t("social.inbox")}</p>
    <button class="pill-button" type="button" disabled>{t("social.invite")}</button>
  </section>
</section>

<style>
  .page {
    overflow-y: auto;
    padding: 3px;
  }

  h1 {
    margin-top: 8px;
  }

  .panel {
    max-width: 720px;
    padding: 20px 24px;
  }

  h2 {
    margin: 0;
    font-size: 18px;
  }

  p {
    max-width: 62ch;
    margin: 8px 0 16px;
    color: var(--text-2);
  }
</style>
