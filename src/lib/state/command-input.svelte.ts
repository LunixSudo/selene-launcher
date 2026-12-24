import { type CommandDraft, CommandEdits } from "#lib/command-edits.ts";
import type { Candidate, CommandGuide } from "#lib/minecraft/commands.ts";
import {
  commandMenu,
  completeCommand,
  invalidCommand,
  invalidCommandCharacters,
} from "#lib/server-console.ts";
import type { ServerDetails } from "./servers-details.svelte.ts";

export class CommandInput {
  get paper() {
    return this.details().paper;
  }
  element = $state.raw<HTMLInputElement | null>(null);
  issue = $state<"commandsFailed" | "commandsPartial">();
  private guide = $state.raw<CommandGuide>();
  private commands = $derived.by(() => {
    const help = this.details().output.commandHelp;
    return help ? this.guide?.withHelp(help) : this.guide;
  });
  private caret = $state<number>();
  private selection = $state(0);
  private moved = false;
  private showingHint = false;
  private dismissed = false;
  private composing = false;
  private readonly edits = new CommandEdits();
  private before?: CommandDraft;
  private reload = $state(0);
  private pasteBlocked = $state(false);
  invalid = $derived.by(() => this.pasteBlocked || invalidCommand(this.details().command));

  help = $derived.by(() => {
    const details = this.details();
    if (
      this.invalid ||
      this.caret === undefined ||
      !details.running ||
      details.output.phase === "stopping"
    )
      return;
    return (
      this.paper.help ??
      this.commands?.complete(details.command, this.caret, details.output.players)
    );
  });
  count = $derived(this.help?.options.length ?? 0);
  active = $derived(Math.min(this.selection, this.count - 1));
  menu = $derived.by(() => commandMenu(this.details().output.height));
  first = $derived(
    Math.max(
      0,
      Math.min(this.active - Math.floor(this.menu.rows / 2), this.count - this.menu.rows),
    ),
  );
  visible = $derived(this.help?.options.slice(this.first, this.first + this.menu.rows) ?? []);

  constructor(private readonly details: () => ServerDetails) {
    $effect(() => {
      const current = this.details();
      this.issue = undefined;
      if (!current.running || current.output.phase === "stopping") return;
      void this.reload;
      let active = true;
      const declared = current.declaredCommands();
      const resources = current.commandResources();
      import("#lib/minecraft/commands.ts")
        .then(({ loadCommands }) => loadCommands(current.version))
        .then(
          (guide) => {
            if (!active) return;
            this.guide = declared ? guide.withPlugins([]) : guide;
            void declared?.then((plugins) => {
              if (!active) return;
              if (!plugins) this.issue = "commandsPartial";
              else if (plugins.length) this.guide = this.guide?.withPlugins(plugins);
            });
            void resources?.then((world) => {
              if (!active) return;
              if (!world) this.issue = "commandsPartial";
              else this.guide = this.guide?.withResources(world);
            });
          },
          () => {
            if (active) this.issue = "commandsFailed";
          },
        );
      return () => {
        active = false;
        this.paper.clear();
        this.guide = undefined;
      };
    });
  }

  private show(explicit = false) {
    this.paper.clear();
    if (!this.element) return;
    const { value, selectionStart, selectionEnd } = this.element;
    this.selection = 0;
    this.moved = false;
    this.dismissed = false;
    this.showingHint = false;
    this.caret =
      !this.composing && selectionStart === selectionEnd && (value || explicit)
        ? (selectionStart ?? undefined)
        : undefined;
  }

  hide = () => {
    this.paper.clear();
    this.caret = undefined;
    this.dismissed = true;
  };

  requestPaper = () => {
    if (!this.element || this.composing || this.invalid || this.paper.pending) return;
    this.element.focus();
    this.show(true);
    if (this.caret !== undefined) this.paper.request(this.element.value, this.caret);
  };

  private suggestWhileTyping() {
    const { caret, element } = this;
    if (!element || !caret || !this.paper.automatic || this.invalid || this.composing) return;
    const text = element.value;
    this.paper.request(
      text,
      caret,
      () =>
        element.isConnected &&
        element === element.ownerDocument.activeElement &&
        element.value === text &&
        element.selectionStart === caret &&
        element.selectionEnd === caret &&
        this.details().command === text &&
        !this.invalid &&
        !this.composing &&
        !this.moved &&
        !this.dismissed,
    );
  }

  paste = (event: ClipboardEvent) => {
    const pasted = event.clipboardData?.getData("text/plain");
    if (!pasted || !this.element) return;
    const { value, selectionStart, selectionEnd, maxLength } = this.element;
    const retained = value.length - ((selectionEnd ?? 0) - (selectionStart ?? 0));
    if (pasted.length + retained <= maxLength && !invalidCommandCharacters(pasted)) return;
    event.preventDefault();
    this.pasteBlocked = true;
    this.hide();
  };

  private draft(element: HTMLInputElement): CommandDraft {
    const { value, selectionStart, selectionEnd, selectionDirection } = element;
    return {
      text: value,
      start: selectionStart ?? value.length,
      end: selectionEnd ?? value.length,
      direction: selectionDirection ?? "none",
    };
  }

  beforeInput = (event: InputEvent) => {
    const { inputType } = event;
    if (event.cancelable && (inputType === "historyUndo" || inputType === "historyRedo")) {
      event.preventDefault();
      this.restore(inputType === "historyRedo");
      return;
    }
    this.before = this.element ? this.draft(this.element) : undefined;
  };

  input = (event: Event) => {
    if (!this.element) return;
    this.pasteBlocked = false;
    const current = this.details();
    if (this.before?.text === current.command && event instanceof InputEvent)
      this.edits.record(this.before, this.draft(this.element), event.inputType, event.timeStamp);
    else this.edits.clear();
    this.before = undefined;
    current.command = this.element.value;
    current.history.reset();
    this.show();
    if (!(event instanceof InputEvent && event.isComposing)) this.suggestWhileTyping();
  };

  composition = (event: CompositionEvent) => {
    this.composing = event.type === "compositionstart";
    this.show();
    if (!this.composing) this.suggestWhileTyping();
  };

  select = () => this.show();

  move(delta: number) {
    if (!this.count) return;
    if (!this.paper.help) this.paper.clear();
    this.selection = (this.active + (delta % this.count) + this.count) % this.count;
    this.moved = true;
  }

  wheel = (node: HTMLElement) => {
    const scroll = (event: WheelEvent) => {
      if (!event.deltaY || event.ctrlKey) return;
      event.preventDefault();
      this.move(Math.sign(event.deltaY));
    };
    node.addEventListener("wheel", scroll, { passive: false });
    return () => node.removeEventListener("wheel", scroll);
  };

  private replace({ text, start, end, direction }: CommandDraft) {
    if (!this.element) return;
    this.before = undefined;
    this.pasteBlocked = false;
    this.details().command = text;
    this.element.value = text;
    this.element.setSelectionRange(start, end, direction);
  }

  private restore(redo: boolean) {
    if (!this.element) return;
    const saved = this.edits.restore(this.draft(this.element), redo);
    if (!saved) return;
    this.details().history.reset();
    this.replace(saved);
    this.show();
  }

  choose(candidate: Candidate) {
    const help = this.help;
    if (!help || !this.element) return;
    const { text, caret } = completeCommand(this.element.value, help, candidate);
    if (text.length > this.element.maxLength) return;
    this.details().history.reset();
    const after = { text, start: caret, end: caret };
    this.edits.record(this.draft(this.element), after);
    this.replace(after);
    if (candidate.separator || candidate.follow) this.show();
    else this.hide();
  }

  keyup = (event: KeyboardEvent) => {
    if (["Home", "End", "ArrowLeft", "ArrowRight"].includes(event.key)) this.show();
  };

  keydown = (event: KeyboardEvent) => {
    if (!this.element || event.defaultPrevented || event.isComposing || this.composing) return;
    if (
      (event.ctrlKey || event.metaKey) &&
      !event.altKey &&
      (event.code === "KeyZ" || event.code === "KeyY")
    ) {
      event.preventDefault();
      this.restore(event.shiftKey || event.code === "KeyY");
      return;
    }
    if (event.code === "Space" && (event.ctrlKey || event.metaKey)) {
      event.preventDefault();
      if (event.shiftKey && this.paper.session !== undefined) {
        if (!event.repeat) this.requestPaper();
        return;
      }
      if (this.issue && !event.repeat) this.reload++;
      this.show(true);
      return;
    }
    if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
    const key = event.key;
    if (key === "Escape" && this.pasteBlocked) {
      event.preventDefault();
      event.stopPropagation();
      this.pasteBlocked = false;
      return;
    }
    if (key === "Escape" && (this.help || this.paper.active)) {
      event.preventDefault();
      event.stopPropagation();
      this.hide();
      return;
    }
    if (this.paper.pending && (key === "Enter" || key === "Tab")) {
      event.preventDefault();
      return;
    }
    if (key === "ArrowDown" || key === "ArrowUp") {
      event.preventDefault();
      const direction = key === "ArrowUp" ? -1 : 1;
      if (this.count) this.move(direction);
      else {
        this.paper.clear();
        const value = this.details().history.move(direction, this.element.value);
        if (value !== this.element.value) this.edits.clear();
        this.replace({ text: value, start: value.length, end: value.length });
        this.caret = undefined;
        this.dismissed = false;
      }
      return;
    }
    if (this.count && (key === "PageDown" || key === "PageUp")) {
      event.preventDefault();
      this.move(key === "PageDown" ? this.menu.rows : -this.menu.rows);
      return;
    }
    if (key === "Tab" && !this.dismissed && this.caret === undefined && this.element.value)
      this.show();
    if (key !== "Tab" && !(key === "Enter" && this.moved)) return;
    if (!this.help) return;
    const candidate = this.help.options[this.active];
    if (candidate) {
      event.preventDefault();
      this.choose(candidate);
    } else if (this.help.usage && !this.showingHint) {
      event.preventDefault();
      this.showingHint = true;
    }
  };

  submit = (event: SubmitEvent) => {
    event.preventDefault();
    if (this.invalid || this.composing || this.paper.pending || this.details().busy) return;
    this.hide();
    const current = this.details();
    void current.sendCommand()?.then(() => {
      if (!current.command) this.edits.clear();
    });
  };
}
