import { api } from "#lib/api.ts";

type Phase =
  "initial" | "checking" | "readFailed" | "review" | "saving" | "saveFailed" | "accepted";

export class Privacy {
  phase = $state<Phase>("initial");
  updated = $state(false);

  get accepted() {
    return this.phase === "accepted";
  }

  async check() {
    if (this.phase !== "initial" && this.phase !== "readFailed") return;
    this.phase = "checking";
    try {
      const status = await api.privacyStatus();
      this.updated = status.updated;
      this.phase = status.accepted ? "accepted" : "review";
    } catch {
      this.phase = "readFailed";
    }
  }

  async accept() {
    if (this.phase !== "review" && this.phase !== "saveFailed") return;
    this.phase = "saving";
    try {
      await api.acceptPrivacy();
      this.phase = "accepted";
    } catch {
      this.phase = "saveFailed";
    }
  }
}
