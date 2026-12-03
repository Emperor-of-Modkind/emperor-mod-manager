import type { CatalogHit, CollectionHit } from "./types";

export type AppTab =
  | "setup"
  | "library"
  | "friends"
  | "browse"
  | "downloads"
  | "tools"
  | "settings";

export type LibraryTab = "games" | "collections";

export type DetailTab = "info" | "files";

export type BrowseDetailRef =
  | { kind: "mod"; hit: CatalogHit; tab: DetailTab }
  | { kind: "collection"; hit: CollectionHit; tab: DetailTab };

export type NavEntry = {
  tab: AppTab;
  libraryTab?: LibraryTab;
  browseReturnTab: AppTab | null;
  browseDetail: BrowseDetailRef | null;
  libraryDetail: { gameId: string } | null;
  gameSavedDetailId: string | null;
  savedDetailId: string | null;
  friendPeerId?: string | null;
  friendCollectionId?: string | null;
};

export class AppNavHistory {
  private entries: NavEntry[];
  private index: number;

  constructor(initial: NavEntry) {
    this.entries = [initial];
    this.index = 0;
  }

  get length(): number {
    return this.entries.length;
  }

  get currentIndex(): number {
    return this.index;
  }

  current(): NavEntry {
    return this.entries[this.index];
  }

  replaceCurrent(entry: NavEntry) {
    this.entries[this.index] = entry;
  }

  push(entry: NavEntry) {
    this.entries = this.entries.slice(0, this.index + 1);
    this.entries.push(entry);
    this.index = this.entries.length - 1;
  }

  canBack(): boolean {
    return this.index > 0;
  }

  canForward(): boolean {
    return this.index < this.entries.length - 1;
  }

  back(): NavEntry | null {
    if (!this.canBack()) return null;
    this.index -= 1;
    return this.entries[this.index];
  }

  forward(): NavEntry | null {
    if (!this.canForward()) return null;
    this.index += 1;
    return this.entries[this.index];
  }

  reset(entry: NavEntry) {
    this.entries = [entry];
    this.index = 0;
  }
}
