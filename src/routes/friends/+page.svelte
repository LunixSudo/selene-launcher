<script lang="ts">
  import BackLink from "#lib/components/BackLink.svelte";
  import { t } from "#lib/i18n/index.svelte.ts";
</script>

<section class="page">
  <header>
    <BackLink />
    <h1 class="page-title">{t("social.friends")}</h1>
  </header>
  <section class="panel identity">
    <h2>Selene ID</h2>
    <p>{t("social.requires")} {t("social.account")}</p>
    <button class="pill-button" type="button" disabled>{t("social.add")}</button>
  </section>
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
    flex: none;
    justify-items: start;
    max-width: 960px;
    padding: 24px;
  }

  .identity {
    position: relative;
    isolation: isolate;
    padding-right: min(39%, 336px);
  }

  .identity::before {
    position: absolute;
    inset: 0 0 0 auto;
    z-index: -1;
    width: min(50%, 420px);
    background: url("/covers/island.png") 41% center / cover;
    image-rendering: pixelated;
    mask-image: linear-gradient(90deg, transparent, #000 65%);
    content: "";
  }

  h2 {
    margin: 0;
    font-family: var(--font-display);
    font-size: 20px;
    font-weight: var(--display-weight);
  }

  p {
    max-width: 62ch;
    margin: 8px 0 16px;
    color: var(--text-2);
  }
</style>
