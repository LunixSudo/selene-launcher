import {
  closeSearchPanel,
  findNext,
  findPrevious,
  getSearchQuery,
  openSearchPanel,
  replaceAll,
  replaceNext,
  SearchQuery,
  search,
  setSearchQuery,
} from "@codemirror/search";
import type { EditorState, Text } from "@codemirror/state";
import { type EditorView, runScopeHandlers } from "@codemirror/view";
import { mount, unmount } from "svelte";
import EditorSearchPanel from "#lib/components/EditorSearchPanel.svelte";

// Count enough hits to navigate common configuration files without storing
// every occurrence of a single character in a long log.
const limit = 500;

export function searchMatches(query: SearchQuery, doc: Text) {
  const ranges = [];
  if (query.valid) {
    const cursor = query.getCursor(doc);
    while (ranges.length <= limit) {
      const match = cursor.next();
      if (match.done) break;
      ranges.push(match.value);
    }
  }
  return ranges;
}

export class EditorSearch {
  state = $state.raw<EditorState>();
  replacing = $state(false);
  readonly query = $derived(getSearchQuery(this.current));
  private doc = $derived(this.current.doc);
  private matches = $derived(searchMatches(this.query, this.doc));
  readonly count = $derived.by(() => {
    const { from, to } = this.current.selection.main;
    const index = this.matches.findIndex((match) => match.from === from && match.to === to);
    const total = this.matches.length > limit ? `${limit}+` : String(this.matches.length);
    return index < 0 ? total : `${index + 1} / ${total}`;
  });
  readonly writable = $derived(!this.current.readOnly);

  constructor(private readonly view: EditorView) {}

  private get current() {
    return this.state ?? this.view.state;
  }

  update(patch: Partial<SearchQuery>) {
    const query = new SearchQuery({ ...this.query, ...patch });
    if (!query.eq(this.query)) this.view.dispatch({ effects: setSearchQuery.of(query) });
  }

  move(backwards: boolean) {
    if (this.query.valid) (backwards ? findPrevious : findNext)(this.view);
  }

  replace(all: boolean) {
    if (this.writable && this.query.valid) (all ? replaceAll : replaceNext)(this.view);
  }

  close() {
    closeSearchPanel(this.view);
  }
}

export function editorSearch() {
  let panel: EditorSearch | undefined;
  return {
    extension: search({
      top: true,
      createPanel(view) {
        const dom = document.createElement("div");
        const controls = new EditorSearch(view);
        panel = controls;
        const component = mount(EditorSearchPanel, { target: dom, props: { controls } });
        dom.onkeydown = (event) => {
          if (!event.defaultPrevented && runScopeHandlers(view, event, "search-panel")) {
            event.preventDefault();
          }
        };
        return {
          dom,
          top: true,
          mount() {
            const input = dom.querySelector<HTMLInputElement>("[name=search]");
            input?.setAttribute("main-field", "true");
            input?.select();
          },
          update({ state }) {
            controls.state = state;
          },
          destroy() {
            if (panel === controls) panel = undefined;
            void unmount(component);
          },
        };
      },
    }),
    replace(view: EditorView) {
      openSearchPanel(view);
      if (panel && !view.state.readOnly) panel.replacing = true;
      return true;
    },
  };
}
