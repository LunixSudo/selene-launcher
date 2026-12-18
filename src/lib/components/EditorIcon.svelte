<script module lang="ts">
  const shapes = {
    add: "M4 10h12M10 4v12",
    find: "M14.5 8.5a6 6 0 1 1-12 0 6 6 0 1 1 12 0Zm-1.6 4.4 4.6 4.6",
    commands: "m3 5 5 5-5 5M10 15h7",
    back: "M16.5 10h-13m5.5-5.5L3.5 10 9 15.5",
    up: "M10 17V3m-6 6 6-6 6 6",
    folder:
      "M2 5a1.5 1.5 0 0 1 1.5-1.5H8L10 6h6.5A1.5 1.5 0 0 1 18 7.5v7a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2z",
    file: "M5 2h7l4 4v10.5A1.5 1.5 0 0 1 14.5 18h-9A1.5 1.5 0 0 1 4 16.5v-13A1.5 1.5 0 0 1 5 2Zm6 0v5h5M7 11h6m-6 3h4",
    code: "m5.5 6-4 4 4 4M14.5 6l4 4-4 4M12 3 8 17",
    config:
      "M2 5h4m4 0h8M2 15h8m4 0h4M8 3a2 2 0 1 0 0 4 2 2 0 0 0 0-4Zm4 10a2 2 0 1 0 0 4 2 2 0 0 0 0-4Z",
    archive: "M3 3h14v4H3zm1 4v10h12V7m-8 4h4",
    chevron: "m7.5 4.5 5.5 5.5-5.5 5.5",
    close: "m5 5 10 10M15 5 5 15",
    tree: "M4 3h12a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2Zm4 0v14",
    refresh: "M16.5 8A7 7 0 1 0 17 12M16.5 3v5h-5",
    save: "M3 3h10l4 4v10H3zM6 3v5h7V3M6 17v-5h8v5",
    saved: "m3 10 4.5 4.5L17 5",
    discard: "M3 8a7 7 0 1 1 0 4M3 3v5h5m2-2v4l3 2",
    detach:
      "M8 4H4a1.5 1.5 0 0 0-1.5 1.5V16A1.5 1.5 0 0 0 4 17.5h10.5A1.5 1.5 0 0 0 16 16v-4m-5-9h6v6M17 3l-8 8",
    editor:
      "M16.5 8V5a2 2 0 0 0-2-2h-10a2 2 0 0 0-2 2v10a2 2 0 0 0 2 2H8M3 7h13m1 3 2 2-5.5 5.5-3 .5.5-3z",
  };

  export function fileIcon(name: string) {
    if (/\.(cfg|conf|properties|toml|ini|json5?|jsonc|ya?ml|mcmeta|lang)$/i.test(name))
      return "config";
    return /\.(txt|log|text|md|markdown)$/i.test(name) ? "file" : "code";
  }
</script>

<script lang="ts">
  let { name, size = 16 }: { name: keyof typeof shapes; size?: number } = $props();
</script>

<svg
  width={size}
  height={size}
  aria-hidden="true"
  viewBox="0 0 20 20"
  fill="none"
  stroke="currentColor"
  stroke-width="1.55"
  stroke-linecap="round"
  stroke-linejoin="round"
>
  <path d={shapes[name]} />
</svg>

<style>
  svg {
    flex: none;
  }
</style>
