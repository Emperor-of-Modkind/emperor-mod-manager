import { invoke } from "@tauri-apps/api/core";
import type { EmperorOpenMod } from "./modDeepLink";
import type {
  AutoSortResult,
  AuthorSuggestion,
  BackgroundSettings,
  BannerPersistence,
  BannerTimeouts,
  BethesdaPluginsState,
  LootSortResult,
  MasterlistStatus,
  ModConfigFile,
  SavedPluginEntry,
  BrowseMeta,
  BrowseSearchOpts,
  CatalogSearchPage,
  CatalogSuggestion,
  CatalogSuggestRequest,
  CatalogCoverHit,
  CatalogCoverRequest,
  ShareModMetadataHit,
  ShareModEntry,
  CollectionDetail,
  CollectionModFile,
  CollectionSearchPage,
  CollectionVersionAdvice,
  CollectionVisibility,
  GameLaunchState,
  GlobalLaunchOptions,
  LaunchCommandSource,
  LaunchEnvVar,
  LaunchPreview,
  LaunchResult,
  LoadDiagnosis,
  DetectedGame,
  DownloadItem,
  GameHealth,
  GameInfo,
  GamePluginInfo,
  GameVersionReport,
  ImportResult,
  InstalledCollection,
  CollectionIntegrityReport,
  RetryCollectionModTarget,
  RetryCollectionModsResult,
  IgnoredRequirement,
  ManagedGame,
  ModDetail,
  ModFileInfo,
  MissingRequirements,
  ModioFileInfo,
  ModioModDetail,
  RmModDetail,
  SteamWorkshopItem,
  SteamWorkshopCollectionDetail,
  SteamCmdLoginResult,
  SteamCmdStatus,
  LocalWorkshopItem,
  FomodInstallerView,
  FomodSelection,
  ModOptionSelection,
  ModOptionsView,
  ModSearchPage,
  NexusUser,
  OrphanScan,
  PersistedBanner,
  RemoteBanner,
  RecoveryReport,
  ClearDownloadCacheResult,
  Settings,
  StagedMod,
  StagedModUpdate,
  WineOverrideAdvice,
  ThemePreference,
  ThemeStyle,
  LinuxSystemBackend,
  SystemPalette,
  InstallClickBehavior,
  TsPackageDetail,
  UeLayoutInfo,
  ExportShareResult,
  ShareDecodePreview,
  DetectImportResult,
  ImportCodeResult,
  ShareImportResult,
  ThunderstoreProfileImportResult,
  SavedCollectionEntry,
  SavedCollectionDetail,
  ToolsStatusResponse,
  ToolUpdatesResponse,
  LsfgVkConfig,
  AutoHdrVkConfig,
  GameToolOverrides,
  GameToolsResponse,
  GamePluginToolsGroup,
  PluginToolStatus,
  PluginToolActionResult,
  PluginToolRecommendation,
  AppInfo,
  AppUpdateStatus,
  AppInstallResult,
  FriendsState,
  FriendSyncResult,
  FriendCollectionSyncStatus,
  LibrarySection,
  LibrarySource,
  LauncherInstallOptions,
  LauncherInstallRequest,
  LauncherInstallResult,
  SteamSyncStatus,
  CollectionConflictPlan,
  CollectionPlanSource,
  CollectionResolutionChoices,
  PairedDevice,
  MobilePairingSession,
  DiscoveredDesktop,
  MobileConnectionState,
  DesktopSnapshot,
  RemoteDownloadRequest,
  RemoteDownloadControl,
} from "./types";

export const api = {
  getAppInfo: () => invoke<AppInfo>("get_app_info"),
  checkAppUpdate: () => invoke<AppUpdateStatus>("check_app_update"),
  installAppUpdate: () => invoke<AppInstallResult>("install_app_update"),
  getSettings: () => invoke<Settings>("get_settings"),
  completeInitialSetup: () => invoke<void>("complete_initial_setup"),
  setApiKey: (key: string) => invoke<NexusUser>("set_api_key", { key }),
  validateUser: () => invoke<NexusUser>("validate_user"),
  clearApiKey: () => invoke<void>("clear_api_key"),
  setModioApiKey: (key: string) => invoke<void>("set_modio_api_key", { key }),
  clearModioApiKey: () => invoke<void>("clear_modio_api_key"),
  setAdultContent: (enabled: boolean) =>
    invoke<void>("set_adult_content", { enabled }),
  setGameVersionWarnings: (enabled: boolean) =>
    invoke<void>("set_game_version_warnings", { enabled }),
  setAutoSortBeforeDeploy: (enabled: boolean) =>
    invoke<void>("set_auto_sort_before_deploy", { enabled }),
  setBackgroundSettings: (settings: BackgroundSettings) =>
    invoke<void>("set_background_settings", { settings }),
  setAutoclickFreeDownload: (enabled: boolean) =>
    invoke<void>("set_autoclick_free_download", { enabled }),
  setTheme: (theme: ThemePreference) => invoke<void>("set_theme", { theme }),
  setThemeStyle: (style: ThemeStyle) => invoke<void>("set_theme_style", { style }),
  setAccentColor: (color: string) => invoke<void>("set_accent_color", { color }),
  setLinuxSystemBackend: (backend: LinuxSystemBackend) =>
    invoke<void>("set_linux_system_backend", { backend }),
  getSystemPalette: () => invoke<SystemPalette>("get_system_palette"),
  setInstallClickBehavior: (behavior: InstallClickBehavior) =>
    invoke<void>("set_install_click_behavior", { behavior }),
  setRecentDownloadsLimit: (limit: number) =>
    invoke<void>("set_recent_downloads_limit", { limit }),
  setBannerTimeouts: (timeouts: BannerTimeouts) =>
    invoke<void>("set_banner_timeouts", { timeouts }),
  setBannerPersistence: (persistence: BannerPersistence) =>
    invoke<void>("set_banner_persistence", { persistence }),
  setDismissBannerOnRetry: (enabled: boolean) =>
    invoke<void>("set_dismiss_banner_on_retry", { enabled }),
  getPersistedBanners: () => invoke<PersistedBanner[]>("get_persisted_banners"),
  savePersistedBanners: (banners: PersistedBanner[]) =>
    invoke<void>("save_persisted_banners", { banners }),
  setBrowseGridSize: (size: number) =>
    invoke<void>("set_browse_grid_size", { size }),
  scanModOrphans: () => invoke<OrphanScan>("scan_mod_orphans"),
  clearDownloadCache: () =>
    invoke<ClearDownloadCacheResult>("clear_download_cache"),
  recoverLegacyModData: () =>
    invoke<RecoveryReport>("recover_legacy_mod_data"),
  scanGames: () => invoke<DetectedGame[]>("scan_games"),
  scanLauncherLibraries: (refreshRemote = false) =>
    invoke<LibrarySection[]>("scan_launcher_libraries", { refreshRemote }),
  getLauncherInstallOptions: (source: LibrarySource, externalId: string) =>
    invoke<LauncherInstallOptions>("get_launcher_install_options", {
      source,
      externalId,
    }),
  requestLauncherInstall: (request: LauncherInstallRequest) =>
    invoke<LauncherInstallResult>("request_launcher_install", { request }),
  cancelLauncherInstall: (jobId: string) =>
    invoke<void>("cancel_launcher_install", { jobId }),
  setLibraryGameOverride: (
    gameId: string,
    override: { favorite?: boolean | null; hidden?: boolean | null },
  ) =>
    invoke<void>("set_library_game_override", {
      gameId,
      favorite: override.favorite ?? null,
      hidden: override.hidden ?? null,
    }),
  getSteamSyncStatus: () => invoke<SteamSyncStatus>("get_steam_sync_status"),
  setSteamSyncConfig: (args: {
    steamIdOverride: string | null;
    apiKey: string | null;
    enabled: boolean;
  }) => invoke<SteamSyncStatus>("set_steam_sync_config", args),
  clearSteamApiKey: () => invoke<SteamSyncStatus>("clear_steam_api_key"),
  resolveCatalogCovers: (requests: CatalogCoverRequest[]) =>
    invoke<CatalogCoverHit[]>("resolve_catalog_covers", { requests }),
  resolveShareModMetadata: (mods: ShareModEntry[]) =>
    invoke<ShareModMetadataHit[]>("resolve_share_mod_metadata", { mods }),
  getGameHealth: () => invoke<GameHealth[]>("get_game_health"),
  relinkManagedGame: (oldId: string, newId: string) =>
    invoke<ManagedGame>("relink_managed_game", { oldId, newId }),
  listManaged: () => invoke<ManagedGame[]>("list_managed"),
  manageGame: (game: {
    id: string;
    title: string;
    nexusDomain: string;
    installPath: string;
    launcher: string;
    pluginId: string;
    coverPath?: string | null;
    coverUrl?: string | null;
    projectName?: string | null;
    thunderstoreCommunity?: string | null;
    modioGameId?: number | null;
    steamWorkshopAppId?: number | null;
    raftmoddingEnabled?: boolean | null;
  }) => invoke<ManagedGame>("manage_game", game),
  updateManagedGame: (args: {
    id: string;
    nexusDomain?: string | null;
    projectName?: string | null;
    thunderstoreCommunity?: string | null;
    modioGameId?: number | null;
    steamWorkshopAppId?: number | null;
    raftmoddingEnabled?: boolean | null;
  }) => invoke<ManagedGame>("update_managed_game", args),
  setGameVersion: (id: string, version: string | null) =>
    invoke<ManagedGame>("set_game_version", { id, version }),
  setIgnoredRequirements: (id: string, ignored: IgnoredRequirement[]) =>
    invoke<ManagedGame>("set_ignored_requirements", { id, ignored }),
  setWineOverridesDismissed: (id: string, dismissed: boolean) =>
    invoke<ManagedGame>("set_wine_overrides_dismissed", { id, dismissed }),
  setToolRecommendationsDismissed: (id: string, toolIds: string[]) =>
    invoke<ManagedGame>("set_tool_recommendations_dismissed", { id, toolIds }),
  gameToolRecommendations: (gameId: string) =>
    invoke<PluginToolRecommendation[]>("get_game_tool_recommendations", { gameId }),
  checkModGameVersions: (gameId: string) =>
    invoke<GameVersionReport>("check_mod_game_versions", { gameId }),
  adviseCollectionVersions: (
    gameId: string,
    collections: { id: string; gameVersions?: string[] | null }[],
  ) =>
    invoke<CollectionVersionAdvice[]>("advise_collection_versions", {
      gameId,
      collections: collections.map((c) => ({
        id: c.id,
        gameVersions: c.gameVersions ?? null,
      })),
    }),
  listPlugins: () => invoke<GamePluginInfo[]>("list_plugins"),
  detectUeLayout: (installPath: string, projectName?: string | null) =>
    invoke<UeLayoutInfo | null>("detect_ue_layout", {
      installPath,
      projectName: projectName ?? null,
    }),
  suggestCatalogIds: (title: string, installPath?: string | null) =>
    invoke<CatalogSuggestion>("suggest_catalog_ids", {
      title,
      installPath: installPath ?? null,
    }),
  suggestCatalogIdsBatch: (requests: CatalogSuggestRequest[]) =>
    invoke<Record<string, CatalogSuggestion>>("suggest_catalog_ids_batch", {
      requests,
    }),
  backfillSteamWorkshopCatalogs: () =>
    invoke<ManagedGame[]>("backfill_steam_workshop_catalogs"),
  unmanageGame: (id: string) => invoke<void>("unmanage_game", { id }),
  getUnmanageCollectionStatus: (gameId: string) =>
    invoke<{
      has_portable_mods: boolean;
      mod_count: number;
      skipped_count: number;
      already_saved: boolean;
      default_name: string;
    }>("get_unmanage_collection_status", { gameId }),
  setActiveGame: (id: string) => invoke<void>("set_active_game", { id }),
  searchMods: (domain: string, query: string, opts: BrowseSearchOpts = {}) =>
    invoke<ModSearchPage>("search_mods", {
      domain,
      query,
      sort: opts.sort ?? null,
      category: opts.category ?? null,
      tagsInclude: opts.tagsInclude ?? null,
      tagsExclude: opts.tagsExclude ?? null,
      gameVersion: opts.gameVersion ?? null,
      author: opts.author ?? null,
      offset: opts.offset ?? null,
      count: opts.count ?? null,
    }),
  searchCatalog: (
    gameId: string,
    query: string,
    opts: BrowseSearchOpts & { sourceFilter?: string | null } = {},
  ) =>
    invoke<CatalogSearchPage>("search_catalog", {
      gameId,
      query,
      sourceFilter: opts.sourceFilter ?? null,
      sort: opts.sort ?? null,
      category: opts.category ?? null,
      tagsInclude: opts.tagsInclude ?? null,
      tagsExclude: opts.tagsExclude ?? null,
      gameVersion: opts.gameVersion ?? null,
      author: opts.author ?? null,
      offset: opts.offset ?? null,
      count: opts.count ?? null,
    }),
  suggestAuthors: (gameId: string, query: string) =>
    invoke<AuthorSuggestion[]>("suggest_authors", { gameId, query }),
  getThunderstorePackage: (
    community: string,
    namespace: string,
    name: string,
  ) =>
    invoke<TsPackageDetail>("get_thunderstore_package", {
      community,
      namespace,
      name,
    }),
  downloadThunderstoreMod: (args: {
    gameId: string;
    community: string;
    namespace: string;
    name: string;
    version?: string | null;
    recordAsModpack?: boolean | null;
    resolutions?: CollectionResolutionChoices | null;
  }) => invoke<StagedMod[]>("download_thunderstore_mod", args),
  getModioMod: (gameId: number, modId: number) =>
    invoke<ModioModDetail>("get_modio_mod", { gameId, modId }),
  modioFiles: (gameId: number, modId: number) =>
    invoke<ModioFileInfo[]>("modio_files", { gameId, modId }),
  downloadModioMod: (args: {
    gameId: string;
    modioGameId: number;
    modId: number;
    fileId?: number | null;
    name: string;
    version?: string | null;
    installDeps?: boolean | null;
  }) => invoke<StagedMod[]>("download_modio_mod", args),
  getSteamWorkshopMod: (publishedFileId: number) =>
    invoke<SteamWorkshopItem>("get_steam_workshop_mod", { publishedFileId }),
  getSteamWorkshopCollection: (collectionId: number) =>
    invoke<SteamWorkshopCollectionDetail>("get_steam_workshop_collection", {
      collectionId,
    }),
  checkSteamcmdStatus: () => invoke<SteamCmdStatus>("check_steamcmd_status"),
  installSteamcmd: () => invoke<SteamCmdStatus>("install_steamcmd"),
  setSteamcmdPath: (path: string | null) =>
    invoke<SteamCmdStatus>("set_steamcmd_path", { path }),
  steamcmdLogin: (args: {
    username: string;
    password: string;
    guardCode?: string | null;
  }) => invoke<SteamCmdLoginResult>("steamcmd_login", args),
  steamcmdLoginCancel: () => invoke<void>("steamcmd_login_cancel"),
  steamcmdTestSession: () =>
    invoke<SteamCmdLoginResult>("steamcmd_test_session"),
  steamcmdLogout: () => invoke<SteamCmdStatus>("steamcmd_logout"),
  openSteamWorkshopSubscribe: (publishedFileId: number) =>
    invoke<void>("open_steam_workshop_subscribe", { publishedFileId }),
  scanLocalSteamWorkshop: (gameId: string) =>
    invoke<LocalWorkshopItem[]>("scan_local_steam_workshop", { gameId }),
  importLocalSteamWorkshopMods: (gameId: string, publishedFileIds: number[]) =>
    invoke<StagedMod[]>("import_local_steam_workshop_mods", {
      gameId,
      publishedFileIds,
    }),
  downloadSteamWorkshopMod: (args: {
    gameId: string;
    appId: number;
    publishedFileId: number;
    name: string;
    installDeps?: boolean | null;
  }) => invoke<StagedMod[]>("download_steam_workshop_mod", args),
  downloadSteamWorkshopCollection: (args: {
    gameId: string;
    appId: number;
    collectionId: number;
  }) => invoke<InstalledCollection>("download_steam_workshop_collection", args),
  getRaftmoddingMod: (slug: string) =>
    invoke<RmModDetail>("get_raftmodding_mod", { slug }),
  downloadRaftmoddingMod: (args: {
    gameId: string;
    modSlug: string;
    versionId?: number | null;
    name?: string | null;
    version?: string | null;
  }) => invoke<StagedMod>("download_raftmodding_mod", args),
  getMod: (domain: string, modId: number) =>
    invoke<ModDetail>("get_mod", { domain, modId }),
  missingNexusRequirements: (gameId: string, stagedId?: string | null) =>
    invoke<MissingRequirements>("missing_nexus_requirements", {
      gameId,
      stagedId: stagedId ?? null,
    }),
  nexusModRequirements: (args: {
    gameId: string;
    domain: string;
    modId: number;
    name: string;
  }) =>
    invoke<MissingRequirements>("nexus_mod_requirements", {
      gameId: args.gameId,
      domain: args.domain,
      modId: args.modId,
      name: args.name,
    }),
  steamModRequirements: (args: {
    gameId: string;
    appId: number;
    publishedFileId: number;
    name: string;
  }) =>
    invoke<MissingRequirements>("steam_mod_requirements", {
      gameId: args.gameId,
      appId: args.appId,
      publishedFileId: args.publishedFileId,
      name: args.name,
    }),
  raftmoddingModRequirements: (args: {
    gameId: string;
    modSlug: string;
    name: string;
  }) =>
    invoke<MissingRequirements>("raftmodding_mod_requirements", {
      gameId: args.gameId,
      modSlug: args.modSlug,
      name: args.name,
    }),
  linkStagedRequirements: (
    gameId: string,
    requirementId: string,
    requiredBy: string[],
  ) =>
    invoke<void>("link_staged_requirements", {
      gameId,
      requirementId,
      requiredBy,
    }),
  getGame: (domain: string) => invoke<GameInfo>("get_game", { domain }),
  modFiles: (domain: string, modId: number) =>
    invoke<ModFileInfo[]>("mod_files", { domain, modId }),
  searchCollections: (
    domain: string,
    query: string,
    opts: BrowseSearchOpts = {},
  ) =>
    invoke<CollectionSearchPage>("search_collections", {
      domain,
      query,
      sort: opts.sort ?? null,
      category: opts.category ?? null,
      tagsInclude: opts.tagsInclude ?? null,
      tagsExclude: opts.tagsExclude ?? null,
      gameVersion: opts.gameVersion ?? null,
      author: opts.author ?? null,
      offset: opts.offset ?? null,
      count: opts.count ?? null,
    }),
  searchCollectionCatalog: (
    gameId: string,
    query: string,
    opts: BrowseSearchOpts & { sourceFilter?: string | null } = {},
  ) =>
    invoke<CollectionSearchPage>("search_collection_catalog", {
      gameId,
      query,
      sourceFilter: opts.sourceFilter ?? null,
      sort: opts.sort ?? null,
      category: opts.category ?? null,
      tagsInclude: opts.tagsInclude ?? null,
      tagsExclude: opts.tagsExclude ?? null,
      gameVersion: opts.gameVersion ?? null,
      author: opts.author ?? null,
      offset: opts.offset ?? null,
      count: opts.count ?? null,
    }),
  browseMeta: (domain: string) => invoke<BrowseMeta>("browse_meta", { domain }),
  getCollection: (args: { slug: string; domain?: string | null }) =>
    invoke<CollectionDetail>("get_collection", {
      slug: args.slug,
      domain: args.domain ?? null,
    }),
  downloadMod: (args: {
    gameId: string;
    domain: string;
    modId: number;
    fileId: number;
    name: string;
    version?: string | null;
    replaceStagedId?: string | null;
    fileName?: string | null;
  }) =>
    invoke<StagedMod>("download_mod", {
      gameId: args.gameId,
      domain: args.domain,
      modId: args.modId,
      fileId: args.fileId,
      name: args.name,
      version: args.version ?? null,
      replaceStagedId: args.replaceStagedId ?? null,
      fileName: args.fileName ?? null,
    }),
  openDownloadAssist: (args: {
    gameId: string;
    domain: string;
    modId: number;
    fileId: number;
    name: string;
    batchId?: string | null;
    replaceStagedId?: string | null;
    version?: string | null;
    fileName?: string | null;
  }) =>
    invoke<void>("open_download_assist", {
      gameId: args.gameId,
      domain: args.domain,
      modId: args.modId,
      fileId: args.fileId,
      name: args.name,
      batchId: args.batchId ?? null,
      replaceStagedId: args.replaceStagedId ?? null,
      version: args.version ?? null,
      fileName: args.fileName ?? null,
    }),
  setAssistBounds: (bounds: {
    x: number;
    y: number;
    width: number;
    height: number;
  }) => invoke<void>("set_assist_bounds", bounds),
  setAssistVisible: (visible: boolean) =>
    invoke<void>("set_assist_visible", { visible }),
  closeDownloadAssist: () => invoke<void>("close_download_assist"),
  openNexusWebsiteLogin: () => invoke<void>("open_nexus_website_login"),
  openModioWebsiteLogin: () => invoke<void>("open_modio_website_login"),
  reloadAssistWebview: () => invoke<void>("reload_assist_webview"),
  confirmNexusWebsiteLogin: () => invoke<void>("confirm_nexus_website_login"),
  clearAssistSession: () => invoke<void>("clear_assist_session"),
  clearModioSession: () => invoke<void>("clear_modio_session"),
  collectionFiles: (args: { slug: string; revision?: number | null }) =>
    invoke<CollectionModFile[]>("collection_files", {
      slug: args.slug,
      revision: args.revision ?? null,
    }),
  installCollection: (args: {
    gameId: string;
    slug: string;
    revision?: number | null;
    includeOptional: boolean;
    name?: string | null;
    resolutions?: CollectionResolutionChoices | null;
  }) => invoke<number>("install_collection", args),
  importThunderstoreProfile: (
    gameId: string,
    code: string,
    resolutions?: CollectionResolutionChoices | null,
  ) =>
    invoke<ThunderstoreProfileImportResult>("import_thunderstore_profile", {
      gameId,
      code,
      resolutions: resolutions ?? null,
    }),
  exportShareCode: (gameId: string, name?: string | null) =>
    invoke<ExportShareResult>("export_share_code", {
      gameId,
      name: name ?? null,
    }),
  writeShareFile: (path: string, code: string) =>
    invoke<void>("write_share_file", { path, code }),
  readShareFile: (path: string) => invoke<string>("read_share_file", { path }),
  decodeShareCode: (code: string) =>
    invoke<ShareDecodePreview>("decode_share_code", { code }),
  detectImportCode: (code: string) =>
    invoke<DetectImportResult>("detect_import_code", { code }),
  importCode: (
    gameId: string,
    code: string,
    name?: string | null,
    resolutions?: CollectionResolutionChoices | null,
  ) =>
    invoke<ImportCodeResult>("import_code", {
      gameId,
      code,
      name: name ?? null,
      resolutions: resolutions ?? null,
    }),
  importShareCode: (
    gameId: string,
    code: string,
    name?: string | null,
    resolutions?: CollectionResolutionChoices | null,
  ) =>
    invoke<ShareImportResult>("import_share_code", {
      gameId,
      code,
      name: name ?? null,
      resolutions: resolutions ?? null,
    }),
  recordEmperorShare: (args: {
    gameId: string;
    collectionId: string;
    name: string;
    code?: string | null;
    files: { domain: string; modId: number; fileId: number }[];
    memberIds?: string[] | null;
    existingModIds?: string[] | null;
  }) =>
    invoke<InstalledCollection>("record_emperor_share", {
      gameId: args.gameId,
      collectionId: args.collectionId,
      name: args.name,
      code: args.code ?? null,
      files: args.files,
      memberIds: args.memberIds ?? null,
      existingModIds: args.existingModIds ?? null,
    }),
  emperorShareId: (code: string) => invoke<string>("emperor_share_id", { code }),
  listSavedCollections: () =>
    invoke<SavedCollectionEntry[]>("list_saved_collections"),
  saveCollectionCode: (args: {
    code: string;
    name?: string | null;
    sourceGameId?: string | null;
  }) =>
    invoke<SavedCollectionEntry>("save_collection_code", {
      code: args.code,
      name: args.name ?? null,
      sourceGameId: args.sourceGameId ?? null,
    }),
  getSavedCollection: (id: string) =>
    invoke<SavedCollectionDetail>("get_saved_collection", { id }),
  renameSavedCollection: (id: string, name: string) =>
    invoke<SavedCollectionEntry>("rename_saved_collection", { id, name }),
  renameInstalledCollection: (
    gameId: string,
    collectionId: string,
    name: string,
  ) =>
    invoke<InstalledCollection>("rename_installed_collection", {
      gameId,
      collectionId,
      name,
    }),
  deleteSavedCollection: (id: string) =>
    invoke<void>("delete_saved_collection", { id }),
  listInstalledCollections: (gameId: string) =>
    invoke<InstalledCollection[]>("list_installed_collections", { gameId }),
  saveCollectionChanges: (gameId: string, collectionId: string) =>
    invoke<InstalledCollection>("save_collection_changes", {
      gameId,
      collectionId,
    }),
  setCollectionAutoSave: (
    gameId: string,
    collectionId: string,
    autoSave: boolean,
  ) =>
    invoke<InstalledCollection>("set_collection_auto_save", {
      gameId,
      collectionId,
      autoSave,
    }),
  uninstallCollection: (gameId: string, collectionId: string) =>
    invoke<number>("uninstall_collection", { gameId, collectionId }),
  checkInstalledCollectionsLocal: (gameId: string) =>
    invoke<CollectionIntegrityReport[]>("check_installed_collections_local", {
      gameId,
    }),
  checkCollectionIntegrity: (
    gameId: string,
    collectionId: string,
    checkRemote = true,
  ) =>
    invoke<CollectionIntegrityReport>("check_collection_integrity", {
      gameId,
      collectionId,
      checkRemote,
    }),
  retryCollectionMods: (
    gameId: string,
    collectionId: string,
    targets: RetryCollectionModTarget[],
  ) =>
    invoke<RetryCollectionModsResult>("retry_collection_mods", {
      gameId,
      collectionId,
      targets,
    }),
  setModCollections: (gameId: string, modId: string, collectionIds: string[]) =>
    invoke<StagedMod>("set_mod_collections", { gameId, modId, collectionIds }),
  recordNexusCollection: (args: {
    gameId: string;
    slug: string;
    name: string;
    revision?: number | null;
    files: { modId: number; fileId: number }[];
    existingModIds?: string[] | null;
  }) =>
    invoke<InstalledCollection>("record_nexus_collection", {
      gameId: args.gameId,
      slug: args.slug,
      name: args.name,
      revision: args.revision ?? null,
      files: args.files,
      existingModIds: args.existingModIds ?? null,
    }),
  handleNxm: (url: string) => invoke<DownloadItem>("handle_nxm", { url }),
  takePendingEmperorModLink: () =>
    invoke<EmperorOpenMod | null>("take_pending_emperor_mod_link"),
  takePendingEmperorFriendLink: () =>
    invoke<string | null>("take_pending_emperor_friend_link"),
  importMods: (args: { gameId: string; paths: string[] }) =>
    invoke<ImportResult>("import_mods", args),
  importAssistDownload: (path: string) =>
    invoke<StagedMod | null>("import_assist_download", { path }),
  listMods: (gameId: string) => invoke<StagedMod[]>("list_mods", { gameId }),
  wineOverrideAdvice: (gameId: string) =>
    invoke<WineOverrideAdvice | null>("wine_override_advice", { gameId }),
  applyWineOverrides: (gameId: string) =>
    invoke<WineOverrideAdvice | null>("apply_wine_overrides", { gameId }),
  fillStagedPictures: (gameId: string) =>
    invoke<StagedMod[]>("fill_staged_pictures", { gameId }),
  checkStagedModUpdates: (gameId: string) =>
    invoke<StagedModUpdate[]>("check_staged_mod_updates", { gameId }),
  updateStagedMod: (gameId: string, stagedId: string) =>
    invoke<StagedMod>("update_staged_mod", { gameId, stagedId }),
  setModEnabled: (gameId: string, modId: string, enabled: boolean) =>
    invoke<void>("set_mod_enabled", { gameId, modId, enabled }),
  setLoadOrder: (gameId: string, orderedIds: string[]) =>
    invoke<void>("set_load_order", { gameId, orderedIds }),
  autoSortStagedMods: (gameId: string) =>
    invoke<AutoSortResult>("auto_sort_staged_mods", { gameId }),
  getBethesdaPlugins: (gameId: string) =>
    invoke<BethesdaPluginsState>("get_bethesda_plugins", { gameId }),
  setBethesdaPluginOrder: (gameId: string, plugins: SavedPluginEntry[]) =>
    invoke<BethesdaPluginsState>("set_bethesda_plugin_order", { gameId, plugins }),
  sortBethesdaPlugins: (gameId: string) =>
    invoke<LootSortResult>("sort_bethesda_plugins", { gameId }),
  updateLootMasterlist: (gameId: string) =>
    invoke<MasterlistStatus>("update_loot_masterlist", { gameId }),
  getModOptions: (gameId: string, modId: string) =>
    invoke<ModOptionsView | null>("get_mod_options", { gameId, modId }),
  setModOptions: (gameId: string, modId: string, selection: ModOptionSelection) =>
    invoke<ModOptionSelection>("set_mod_options", { gameId, modId, selection }),
  listModsWithOptions: (gameId: string) =>
    invoke<string[]>("list_mods_with_options", { gameId }),
  listModsWithConfigFiles: (gameId: string) =>
    invoke<string[]>("list_mods_with_config_files", { gameId }),
  listModConfigFiles: (gameId: string, modId: string) =>
    invoke<ModConfigFile[]>("list_mod_config_files", { gameId, modId }),
  saveModConfigFile: (
    gameId: string,
    modId: string,
    relPath: string,
    content: string,
  ) => invoke<void>("save_mod_config_file", { gameId, modId, relPath, content }),
  getFomodInstaller: (
    gameId: string,
    modId: string,
    selection?: FomodSelection | null,
  ) =>
    invoke<FomodInstallerView | null>(
      "get_fomod_installer",
      selection != null ? { gameId, modId, selection } : { gameId, modId },
    ),
  setFomodSelection: (gameId: string, modId: string, selection: FomodSelection) =>
    invoke<FomodSelection>("set_fomod_selection", { gameId, modId, selection }),
  listModsNeedingFomod: (gameId: string) =>
    invoke<string[]>("list_mods_needing_fomod", { gameId }),
  removeMod: (gameId: string, modId: string) =>
    invoke<void>("remove_mod", { gameId, modId }),
  removeAllMods: (gameId: string) =>
    invoke<void>("remove_all_mods", { gameId }),
  launchModded: (gameId: string) => invoke<LaunchResult>("launch_modded", { gameId }),
  launchUnmodded: (gameId: string) =>
    invoke<GameLaunchState>("launch_unmodded", { gameId }),
  revertDeployment: (gameId: string) =>
    invoke<void>("revert_deployment", { gameId }),
  getLaunchState: (gameId: string) =>
    invoke<GameLaunchState>("get_launch_state", { gameId }),
  hasActiveDeployment: (gameId: string) =>
    invoke<boolean>("has_active_deployment", { gameId }),
  closeGame: (gameId: string) => invoke<void>("close_game", { gameId }),
  setLaunchCommandSource: (gameId: string, source: LaunchCommandSource) =>
    invoke<void>("set_launch_command_source", { gameId, source }),
  getLaunchPreview: (gameId: string) =>
    invoke<LaunchPreview>("get_launch_preview", { gameId }),
  setGameLaunchOptions: (
    gameId: string,
    source: LaunchCommandSource,
    customEnvVars: LaunchEnvVar[],
    customWrapper: string | null,
    customLaunchArgs: string | null,
    customRawCommand: string | null,
    useGlobalLaunchOptions: boolean,
  ) =>
    invoke<LaunchPreview>("set_game_launch_options", {
      gameId,
      source,
      customEnvVars,
      customWrapper,
      customLaunchArgs,
      customRawCommand,
      useGlobalLaunchOptions,
    }),
  setGlobalLaunchOptions: (options: GlobalLaunchOptions) =>
    invoke<GlobalLaunchOptions>("set_global_launch_options", { options }),
  diagnoseLoad: (gameId: string) =>
    invoke<LoadDiagnosis>("diagnose_load", { gameId }),
  listDownloads: () => invoke<DownloadItem[]>("list_downloads"),
  clearRecentDownloads: (ids: string[]) =>
    invoke<void>("clear_recent_downloads", { ids }),
  removeDownload: (id: string) => invoke<void>("remove_download", { id }),
  cancelDownload: (id: string) => invoke<void>("cancel_download", { id }),
  cancelDownloadBatch: (batchId: string) =>
    invoke<void>("cancel_download_batch", { batchId }),
  pauseDownload: (id: string) => invoke<void>("pause_download", { id }),
  resumeDownload: (id: string) => invoke<void>("resume_download", { id }),
  restartDownload: (id: string) => invoke<void>("restart_download", { id }),
  forceResetDownload: (id: string) => invoke<void>("force_reset_download", { id }),
  getToolsStatus: () => invoke<ToolsStatusResponse>("get_tools_status"),
  checkToolUpdates: () => invoke<ToolUpdatesResponse>("check_tool_updates"),
  installTool: (tool: "lsfg_vk" | "autohdr_vk") =>
    invoke<ToolsStatusResponse>("install_tool", { tool }),
  getLsfgVkConfig: () => invoke<LsfgVkConfig>("get_lsfg_vk_config"),
  setLsfgVkConfig: (config: LsfgVkConfig) =>
    invoke<void>("set_lsfg_vk_config", { config }),
  getAutohdrVkConfig: () => invoke<AutoHdrVkConfig>("get_autohdr_vk_config"),
  setAutohdrVkConfig: (config: AutoHdrVkConfig) =>
    invoke<void>("set_autohdr_vk_config", { config }),
  detectGameExecutables: (gameId: string) =>
    invoke<string[]>("detect_game_executables", { gameId }),
  getGameTools: (gameId: string) => invoke<GameToolsResponse>("get_game_tools", { gameId }),
  getAllGamePluginTools: () => invoke<GamePluginToolsGroup[]>("get_all_game_plugin_tools"),
  setGameTools: (gameId: string, overrides: GameToolOverrides) =>
    invoke<GameToolsResponse>("set_game_tools", {
      request: { game_id: gameId, overrides },
    }),
  syncGameTools: (gameId: string) => invoke<GameToolsResponse>("sync_game_tools", { gameId }),
  checkGamePluginToolUpdates: (gameId: string) =>
    invoke<PluginToolStatus[]>("check_game_plugin_tool_updates", { gameId }),
  installGamePluginTool: (gameId: string, toolId: string) =>
    invoke<PluginToolActionResult>("install_game_plugin_tool", { gameId, toolId }),
  uninstallGamePluginTool: (gameId: string, toolId: string) =>
    invoke<PluginToolActionResult>("uninstall_game_plugin_tool", { gameId, toolId }),
  getFriendsState: () => invoke<FriendsState>("get_friends_state"),
  setP2pDisplayName: (name: string) =>
    invoke<FriendsState>("set_p2p_display_name", { name }),
  setP2pProfilePicture: (dataUrl: string | null) =>
    invoke<FriendsState>("set_p2p_profile_picture", { dataUrl }),
  setP2pAppearOffline: (appearOffline: boolean) =>
    invoke<FriendsState>("set_p2p_appear_offline", { appearOffline }),
  setCollectionVisibility: (collectionId: string, hidden: boolean) =>
    invoke<FriendsState>("set_collection_visibility", { collectionId, hidden }),
  setCollectionSharing: (collectionId: string, visibility: CollectionVisibility) =>
    invoke<FriendsState>("set_collection_sharing", { collectionId, visibility }),
  setFriendsListVisibility: (visibility: CollectionVisibility) =>
    invoke<FriendsState>("set_friends_list_visibility", { visibility }),
  setAllowMutualConnections: (allow: boolean) =>
    invoke<FriendsState>("set_allow_mutual_connections", { allow }),
  setAllowCacheRelay: (allow: boolean) =>
    invoke<FriendsState>("set_allow_cache_relay", { allow }),
  setShareActiveLoadoutsInFeed: (share: boolean) =>
    invoke<FriendsState>("set_share_active_loadouts_in_feed", { share }),
  setSharePlayingStatus: (share: boolean) =>
    invoke<FriendsState>("set_share_playing_status", { share }),
  addFriendByCode: (code: string) =>
    invoke<FriendsState>("add_friend_by_code", { code }),
  addFriendByPeer: (peerId: string, displayName?: string | null) =>
    invoke<FriendsState>("add_friend_by_peer", {
      peerId,
      displayName: displayName ?? null,
    }),
  cancelQueuedFriendInvite: (peerId: string) =>
    invoke<FriendsState>("cancel_queued_friend_invite", { peerId }),
  respondFriendRequest: (peerId: string, accept: boolean) =>
    invoke<FriendsState>("respond_friend_request", { peerId, accept }),
  removeFriend: (peerId: string) =>
    invoke<FriendsState>("remove_friend", { peerId }),
  refreshFriends: () => invoke<FriendsState>("refresh_friends"),
  markFriendFeedRead: () => invoke<FriendsState>("mark_friend_feed_read"),
  clearFriendFeed: () => invoke<FriendsState>("clear_friend_feed"),
  decodeFriendShareCode: (code: string) =>
    invoke<ShareDecodePreview>("decode_friend_share_code", { code }),
  joinOrSyncFriendCollection: (args: {
    gameId: string;
    peerId: string;
    friendCollectionId: string;
    resolutions?: CollectionResolutionChoices | null;
  }) =>
    invoke<FriendSyncResult>("join_or_sync_friend_collection", {
      gameId: args.gameId,
      peerId: args.peerId,
      friendCollectionId: args.friendCollectionId,
      resolutions: args.resolutions ?? null,
    }),
  finalizeFriendCollectionSync: (args: {
    gameId: string;
    peerId: string;
    friendCollectionId: string;
    shareCode: string;
    memberIds?: string[];
    existingModIds?: string[];
  }) =>
    invoke<InstalledCollection>("finalize_friend_collection_sync", {
      gameId: args.gameId,
      peerId: args.peerId,
      friendCollectionId: args.friendCollectionId,
      shareCode: args.shareCode,
      memberIds: args.memberIds ?? null,
      existingModIds: args.existingModIds ?? null,
    }),
  setFriendCollectionAutoSync: (
    gameId: string,
    collectionId: string,
    autoSync: boolean,
  ) =>
    invoke<void>("set_friend_collection_auto_sync", {
      gameId,
      collectionId,
      autoSync,
    }),
  getFriendCollectionSyncStates: (gameId: string) =>
    invoke<FriendCollectionSyncStatus[]>("get_friend_collection_sync_states", {
      gameId,
    }),
  planCollectionResolution: (gameId: string, source: CollectionPlanSource) =>
    invoke<CollectionConflictPlan>("plan_collection_resolution", {
      gameId,
      source,
    }),
  setCollectionEnabled: (
    gameId: string,
    collectionId: string,
    enabled: boolean,
    protectModIds?: string[] | null,
  ) =>
    invoke<number>("set_collection_enabled", {
      gameId,
      collectionId,
      enabled,
      protectModIds: protectModIds ?? null,
    }),

  // Desktop <-> Mobile companion pairing & management
  startMobilePairing: () => invoke<MobilePairingSession>("start_mobile_pairing"),
  getActiveMobilePairing: () =>
    invoke<MobilePairingSession | null>("get_active_mobile_pairing"),
  cancelMobilePairing: () => invoke<void>("cancel_mobile_pairing"),
  listPairedDevices: () => invoke<PairedDevice[]>("list_paired_devices"),
  revokePairedDevice: (peerId: string) =>
    invoke<boolean>("revoke_paired_device", { peerId }),
  setPairedDevicePermissions: (peerId: string, allowRemoteLaunch: boolean) =>
    invoke<PairedDevice>("set_paired_device_permissions", {
      peerId,
      allowRemoteLaunch,
    }),
  getRemoteAllowRelay: () => invoke<boolean>("get_remote_allow_relay"),
  setRemoteAllowRelay: (enabled: boolean) =>
    invoke<void>("set_remote_allow_relay", { enabled }),
  syncDesktopBanners: (banners: RemoteBanner[]) =>
    invoke<void>("sync_desktop_banners", { banners }),

  // Mobile-side discovery, pairing & iroh remote sync
  discoverLanDesktops: () => invoke<DiscoveredDesktop[]>("discover_lan_desktops"),
  scanPairingQr: () => invoke<string | null>("scan_pairing_qr"),
  pairWithDesktop: (args: {
    desktopEndpointId: string;
    lanAddrs: string[];
    code: string;
    deviceName: string;
    deviceModel: string;
  }) => invoke<MobileConnectionState>("pair_with_desktop", args),
  unpairDesktop: () => invoke<void>("unpair_desktop"),
  getMobileConnectionState: () =>
    invoke<MobileConnectionState>("get_mobile_connection_state"),
  getMobileSnapshot: () => invoke<DesktopSnapshot | null>("get_mobile_snapshot"),
  syncMobileNow: () => invoke<DesktopSnapshot>("sync_mobile_now"),
  getMobileSystemPalette: () =>
    invoke<SystemPalette | null>("get_mobile_system_palette"),
  mobileQueueDownload: (request: RemoteDownloadRequest) =>
    invoke<{ queued_assist?: number } | unknown>("mobile_queue_download", { request }),
  mobileControlDownload: (control: RemoteDownloadControl) =>
    invoke<unknown>("mobile_control_download", { control }),
  mobileSetModEnabled: (gameId: string, modId: string, enabled: boolean) =>
    invoke<unknown>("mobile_set_mod_enabled", { gameId, modId, enabled }),
  mobileSetLoadOrder: (gameId: string, orderedIds: string[]) =>
    invoke<unknown>("mobile_set_load_order", { gameId, orderedIds }),
  mobileSetCollectionEnabled: (
    gameId: string,
    collectionId: string,
    enabled: boolean,
  ) =>
    invoke<unknown>("mobile_set_collection_enabled", {
      gameId,
      collectionId,
      enabled,
    }),
  mobileSetActiveGame: (gameId: string | null) =>
    invoke<unknown>("mobile_set_active_game", { gameId }),
  mobileLaunchGame: (gameId: string, modded: boolean) =>
    invoke<unknown>("mobile_launch_game", { gameId, modded }),
  mobileCloseGame: (gameId: string) =>
    invoke<unknown>("mobile_close_game", { gameId }),
  mobileGetGameCover: (gameId: string) =>
    invoke<string | null>("mobile_get_game_cover", { gameId }),
  mobileCatalogRpc: <T = unknown>(
    method: string,
    params: Record<string, unknown> = {},
  ) => invoke<T>("mobile_catalog_rpc", { method, params }),
  mobileAutoSortMods: (gameId: string) =>
    invoke<AutoSortResult>("mobile_auto_sort_mods", { gameId }),
  mobileSortBethesdaPlugins: (gameId: string) =>
    invoke<LootSortResult>("mobile_sort_bethesda_plugins", { gameId }),
  mobileCheckModUpdates: (gameId: string) =>
    invoke<StagedModUpdate[]>("mobile_check_mod_updates", { gameId }),
  mobileUpdateMod: (gameId: string, modId: string) =>
    invoke<StagedMod & { queued_assist?: number }>("mobile_update_mod", { gameId, modId }),
  mobileUpdateAllMods: (gameId: string) =>
    invoke<{ updated: number; queued_assist?: number; errors: string[] }>(
      "mobile_update_all_mods",
      {
        gameId,
      },
    ),
  mobileGetFomodInstaller: (gameId: string, modId: string) =>
    invoke<FomodInstallerView>("mobile_get_fomod_installer", { gameId, modId }),
  mobileSetFomodSelection: (
    gameId: string,
    modId: string,
    selection: FomodSelection,
  ) =>
    invoke<FomodSelection>("mobile_set_fomod_selection", {
      gameId,
      modId,
      selection,
    }),
  mobileGetFomodImage: (path: string) =>
    invoke<{ data_url: string }>("mobile_get_fomod_image", { path }),
  mobileGetSavedCollection: (id: string) =>
    invoke<SavedCollectionDetail>("mobile_get_saved_collection", { id }),
  mobileCheckCollectionIntegrity: (gameId: string, collectionId: string) =>
    invoke<CollectionIntegrityReport>("mobile_check_collection_integrity", {
      gameId,
      collectionId,
    }),
  mobileSyncFriendCollection: (
    gameId: string,
    peerId: string,
    friendCollectionId: string,
  ) =>
    invoke<unknown>("mobile_sync_friend_collection", {
      gameId,
      peerId,
      friendCollectionId,
    }),
  mobileSaveCollectionChanges: (gameId: string, collectionId: string) =>
    invoke<InstalledCollection>("mobile_save_collection_changes", {
      gameId,
      collectionId,
    }),
  mobileSetCollectionAutoSave: (
    gameId: string,
    collectionId: string,
    autoSave: boolean,
  ) =>
    invoke<InstalledCollection>("mobile_set_collection_auto_save", {
      gameId,
      collectionId,
      autoSave,
    }),
  mobileRenameInstalledCollection: (
    gameId: string,
    collectionId: string,
    name: string,
  ) =>
    invoke<InstalledCollection>("mobile_rename_installed_collection", {
      gameId,
      collectionId,
      name,
    }),
  mobileUninstallCollection: (
    gameId: string,
    collectionId: string,
    removeMods: boolean,
  ) =>
    invoke<unknown>("mobile_uninstall_collection", {
      gameId,
      collectionId,
      removeMods,
    }),
  mobileDismissBanner: (id: number) =>
    invoke<unknown>("mobile_dismiss_banner", { id }),
};
