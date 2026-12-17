// Fake backend for the browser preview. Shapes follow src/types.ts and the
// serde (camelCase) structs in src-tauri/src. Paths are Windows-style because
// the launcher ships for Windows; the preview pretends to be a configured,
// working install (firstRun false, every runtime verified).
//
// URL query options (used by shoot.mjs):
//   ?lang=hu        launcher language (any Language from src/types.ts)
//   ?update=1       pretend a newer release is available
//   ?firstRun=1     show the first-run flow
//   ?theme=paper    color theme preset (ember, obsidian, paper, zinc, chalk, ink, overdose)
import definitions from './fixtures/definitions.json'
import { emit } from './mocks/tauri-event'

const query = new URLSearchParams(location.search)
const language = query.get('lang') || 'hu'
const updateAvailable = query.get('update') === '1'
const firstRun = query.get('firstRun') === '1'
const theme = query.get('theme') || 'onyx'

const APPDATA = 'C:\\Users\\Player\\AppData\\Roaming\\app.skuza.vodka'
const VODKA = 'C:\\Games\\VODKA'
const GAME = 'C:\\Games\\LARP City'

// LaunchOptions::default() in src-tauri/src/config.rs
const defaultLaunch = {
  console: 'series-s',
  resolution: 'default',
  skipIntro: true,
  streamBudget: null,
  cardBudget: null,
  keptMipsMb: null,
  ultimateEdition: false,
  viceCityPack: false,
  dlssPreset: 'default',
  dlssInt8: 'off',
  rt: 'hardware',
  mipBias: null,
  subrenderWorkers: 0,
  lazyPipelines: false,
  prepareMode: 'full',
  perfOverlay: false,
  hidePipelineBanner: false,
  autoMinimize: true,
  gameLanguage: 'auto',
  ultrawide: false,
  disableNativeMods: false,
  allowTearing: true,
  vsync: false,
  asyncCompute: true,
  weatherFix: false,
  rainFix: false,
  gpuCrashDiagnostics: false,
  dsInput: 'auto',
  dsTriggers: true,
  dsTriggerStrength: 'strong',
  dsLightbar: 'dynamic',
  dsHaptics: true,
  dstorageCacheGb: null,
  useMfgUnlocker: true,
  mfgUnlocker: '',
}

const config = {
  paths: {
    gameDir: GAME,
    larpExe: `${VODKA}\\overdose.exe`,
    dataDir: `${VODKA}\\data`,
    cacheDir: `${VODKA}\\cache`,
    bindings: `${GAME}\\bindings.ini`,
    shaderReplace: '',
    modsDir: '',
  },
  // A user who changed a few things from the defaults.
  launch: { ...defaultLaunch, resolution: '2560x1440', perfOverlay: true, weatherFix: true },
  theme: { preset: theme, colors: {} },
  language,
  rememberWindowState: true,
}

// platform::capabilities() for Windows (src-tauri/src/platform/mod.rs)
const platform = {
  updateMode: 'automatic',
  archive: 'overdose-win64.zip',
  profile: true,
  agility: true,
  shortcut: true,
  requiredChecks: ['cpu', 'gamefiles', 'shaders'],
  actions: ['play', 'shaders', 'profile', 'update'],
  runtimeDir: VODKA,
  core: `${VODKA}\\overdose.exe`,
  shaderDir: `${VODKA}\\shaders`,
  dataDir: `${VODKA}\\data`,
  cacheDir: `${VODKA}\\cache`,
  logs: `${APPDATA}\\logs`,
  runnerChoices: [],
  defaultPins: {},
  pickers: [['gameDir', 'directory'], ['larpExe', 'exe']],
  prefixes: null,
  importPath: null,
  keyHints: [['search', 'Ctrl+K']],
  messages: [],
}

// bindings::SINGLE_KEY_ACTIONS
const singleKeyActions = [
  'Headlights', 'QuickThrow', 'SwitchShoulder', 'Dive', 'VehicleAim', 'Horn', 'Handbrake',
  'AircraftYawLeft', 'AircraftYawRight', 'AircraftGear', 'RightStickMouse',
]

// Bindings::default() in src-tauri/src/bindings.rs
const bindings = {
  enabled: true,
  sensitivity: 0.135,
  nativeAim: true,
  aimSensitivity: 0.0015,
  invertY: false,
  menuMouse: true,
  prompts: 'auto',
  keyboardDriving: true,
  vehicleAutoCenter: 'auto',
  nativeActions: true,
  autoPadLayout: true,
  wheelWeaponSwitch: true,
  sprintMode: 'tap',
  keys: {
    A: ['Shift', 'Enter'], AircraftGear: ['G'], AircraftPitchBack: ['Ctrl'], AircraftPitchForward: ['Shift'],
    AircraftYawLeft: ['Q'], AircraftYawRight: ['E'], B: ['R', 'Backspace'], Dive: ['Ctrl'],
    DpadDown: ['Down'], DpadLeft: ['Left'], DpadRight: ['E', 'Right'], DpadUp: ['Up'],
    Focus: ['CapsLock', 'Mouse4'], Handbrake: ['Space'], Headlights: ['H'], Horn: ['N'],
    LB: ['Tab'], LS: ['Ctrl'], LT: ['Mouse2'], LookDown: ['K'], LookLeft: ['J'], LookRight: ['L'],
    LookUp: ['I'], Menu: ['Esc'], MoveDown: ['S'], MoveLeft: ['A'], MoveRight: ['D'], MoveUp: ['W'],
    QuickThrow: ['G'], RB: ['Q', 'Mouse5'], RS: ['C', 'Mouse3'], RT: ['Mouse1'],
    RightStickMouse: ['Alt'], Sprint: [], SwitchShoulder: ['X'], VehicleAim: ['Mouse2'],
    View: ['V'], X: ['Space', 'X'], Y: ['F'],
  },
}
const bindingsSource = { path: `${GAME}\\bindings.ini`, digest: 'b3f1c2d4e5a6978812ab34cd56ef7890' }

// settings.ini values the user changed (choice text, as load_settings returns).
let settings: Record<string, string> = {
  upscaler: 'dlss',
  upscaler_mode: 'quality',
  upscaler_sharpening: '0.3',
  frame_generation: '2x',
  reflex: 'on',
  draw_scale: '90%',
  motion_blur: 'off',
  vignette: 'off',
  first_person_fov: '90',
}

const now = Math.floor(Date.now() / 1000)
const hour = 3600
const day = 24 * hour

const packages = [
  ['agility', 'Direct3D 12 Agility SDK 1.620.2', 'Microsoft’s Direct3D 12 runtime.', 'D3D12'],
  ['sdl', 'SDL3 3.4.20', 'Window and controller support.', ''],
  ['dlss', 'NVIDIA DLSS 310.9.16', 'DLSS upscaling for GeForce RTX.', 'dlss'],
  ['dlss-rr', 'NVIDIA DLSS Ray Reconstruction 310.9.16', 'Reduces noise in reflections and lighting on RTX cards.', 'dlss'],
  ['dlss-latewarp', 'NVIDIA Reflex 2 Frame Warp 310.7', 'Reduces camera input latency on RTX cards (optional).', 'dlss'],
  ['dlss-nr', 'DLSS 5 Neural Rendering 310.9.16 (RTX 50, NVIDIA-signed)', 'Experimental', 'dlss'],
  ['dlss-nr-compat', 'DLSS 5 Neural Rendering 310.9.16 (RTX 20/30/40, unsigned openNR)', 'Experimental', 'dlss-nr-compat'],
  ['dlss-int8', 'DLSS INT8 Accelerator 0.4.3-bugfix2', 'Speeds up DLSS on RTX 20 and 30 series cards.', 'dlss-int8'],
  ['fsr', 'AMD FidelityFX 2.4.0', 'FSR upscaling and 2× frame generation.', 'fsr'],
  ['xess', 'Intel XeSS 3.0.2', 'XeSS upscaling and frame generation.', 'xess'],
].map(([id, title, detail, folder]) => ({
  id, title, detail, folder,
  status: id === 'dlss-nr' || id === 'dlss-nr-compat' || id === 'dlss-latewarp' ? 'Missing' : 'Verified',
  missing: id === 'dlss-latewarp' ? ['nvngx_latewarp.dll'] : id.startsWith('dlss-nr') ? ['nvngx_dlssnr.dll'] : [],
  mismatched: [],
}))

const checks = [
  { id: 'gpu', title: 'Graphics card', status: 'ok', detail: '8 GB · NVIDIA GeForce RTX 3070', fix: null, admin: false, reboot: false },
  { id: 'driver', title: 'NVIDIA driver', status: 'ok', detail: '581.57', fix: null, admin: false, reboot: false },
  { id: 'cpu', title: 'CPU', status: 'ok', detail: '12th Gen Intel(R) Core(TM) i5-12400F · 12 threads', fix: null, admin: false, reboot: false },
  { id: 'memory', title: 'Memory and disk', status: 'ok', detail: '32 GB RAM. 412 GB free on C:.', fix: null, admin: false, reboot: false },
  { id: 'pagefile', title: 'Windows pagefile', status: 'ok', detail: 'System managed: Windows grows it when the game needs more memory.', fix: null, admin: false, reboot: false },
  { id: 'hags', title: 'Hardware-accelerated GPU scheduling', status: 'ok', detail: 'On (needed for DLSS Frame Generation).', fix: null, admin: false, reboot: false },
  { id: 'preset', title: 'Settings for your VRAM', status: 'ok', detail: 'Matches the recommendation for 8 GB: Series S.', fix: null, admin: false, reboot: false },
  { id: 'gamefiles', title: 'Game files', status: 'ok', detail: 'The files the game checks at start are there.', fix: null, admin: false, reboot: false },
  { id: 'shaders', title: 'Shader replacements', status: 'ok', detail: '1,284 replacement shaders found.', fix: null, admin: false, reboot: false },
  { id: 'overlays', title: 'Overlays', status: 'warn', detail: 'Discord running: its overlay can crash Frame Generation or cost frames. Close it if you have problems.', fix: null, admin: false, reboot: false },
  { id: 'remappers', title: 'Controller remappers', status: 'ok', detail: 'None running. If buttons still feel swapped, turn off Steam Input for VODKA (when added to Steam) and the controller\'s own remap app (e.g. SCUF).', fix: null, admin: false, reboot: false },
]

const modsDir = `${VODKA}\\mods`
const modList = {
  folders: [{ path: modsDir, exists: true, default: true, fromEnv: false }],
  mods: [
    ['better_traffic_lights.asi', true],
    ['RealisticWeather.rpf', true],
    ['NoHUDMinimapBlur.asi', false],
    ['vehicle_handling_tweaks.rpf', true],
  ].map(([name, enabled]) => ({
    name, enabled, conflict: false, path: `${modsDir}\\${name}`, folder: modsDir, shadowed: false, viaViceHook: false,
  })),
  noMods: false,
  warnings: [],
  vise: {
    enabled: true,
    canToggle: true,
    pluginsDir: `${GAME}\\vise\\plugins`,
    scriptsDir: `${GAME}\\vise\\scripts`,
    watch: true,
    plugins: [
      { name: 'FreeCamera.dll', enabled: true, conflict: false },
      { name: 'TrainerLite.dll', enabled: false, conflict: false },
    ],
    scripts: [
      { name: 'speedometer.lua', enabled: true, conflict: false },
      { name: 'photo_mode.lua', enabled: true, conflict: false },
    ],
  },
}

const backups = [
  { id: '20261216-213045', path: `${VODKA}\\data\\save-backups\\20261216-213045`, created: now - 18 * hour, slots: 3, reason: 'Manual backup' },
  { id: '20261210-184512', path: `${VODKA}\\data\\save-backups\\20261210-184512`, created: now - 7 * day, slots: 2, reason: 'Before import' },
]

const update = {
  currentVersion: '0.7.6',
  latestVersion: updateAvailable ? '0.7.7' : '0.7.6',
  updateAvailable,
  releaseName: updateAvailable ? 'VODKA 0.7.7' : 'VODKA 0.7.6',
  releaseUrl: 'https://github.com/example/vodka/releases/tag/v0.7.7',
  notes: updateAvailable ? '- Faster shader preparation\n- Fixes rain flicker with Frame Generation' : '',
  assetUrl: updateAvailable ? 'https://github.com/example/vodka/releases/download/v0.7.7/overdose-win64.zip' : null,
  assetSize: updateAvailable ? 48_234_112 : null,
  checksumsUrl: null,
  source: 'GitHub',
}

const logLines = [
  ['launcher', 'launcher', 'info', 'OVERDOSE launcher 0.7.6 started'],
  ['launcher', 'launcher', 'info', `Game folder: ${GAME} (build 1.0.2.1)`],
  ['stdout', 'shaders', 'info', 'Preparing shaders: 18,432 pipelines in cache'],
  ['stdout', 'shaders', 'info', 'Translated 1,204 new shaders in 41.2 s'],
  ['stdout', 'game', 'info', 'D3D12: NVIDIA GeForce RTX 3070 (8192 MB), driver 581.57'],
  ['stdout', 'game', 'info', 'DLSS 310.9.16 Quality: 1707x960 -> 2560x1440'],
  ['stdout', 'game', 'info', 'DLSS Frame Generation 2x enabled, Reflex on'],
  ['stderr', 'game', 'warn', 'Texture streamer: VRAM 7.4 / 8.0 GB, dropping distant mips'],
  ['stdout', 'game', 'info', 'Loaded save slot 2 "Vice Beach"'],
  ['stdout', 'game', 'info', 'fps 92.4  frame 10.8 ms  gpu 9.6 ms'],
  ['stderr', 'game', 'error', 'Mod NoHUDMinimapBlur.asi skipped: disabled'],
  ['launcher', 'launcher', 'info', 'Game exited normally (code 0) after 1h 12m'],
].map(([source, category, level, text]) => ({ source, category, level, text }))

let startupEventsSent = false
function emitStartupEvents(): void {
  if (startupEventsSent) return
  startupEventsSent = true
  setTimeout(() => void emit('process-log', logLines), 400)
}

type Handler = (args: Record<string, any>) => unknown
const ok = () => null


// Performance page: three made-up play sessions (one CSV line per second, as
// larp-gpu's overlay::perf_log writes them). Deterministic, preview only.
const perfNow = Math.floor(Date.UTC(2026, 11, 16, 19, 30) / 1000)
const perfSessions = [
  { name: `session-${perfNow}.csv`, minutes: 24, seed: 1 },
  { name: `session-${perfNow - 86_400}.csv`, minutes: 47, seed: 2 },
  { name: `session-${perfNow - 3 * 86_400}.csv`, minutes: 12, seed: 3 },
]
function perfCsv(minutes: number, seed: number): string {
  let r = seed * 9301 + 49297
  const rand = () => ((r = (r * 9301 + 49297) % 233280) / 233280)
  const lines = ['t_s,fps,low1_fps,shown_fps,gpu_pct,cpu_pct,pc_cpu_pct,vram_mb,vram_budget_mb,ram_mb']
  let vram = 5200
  for (let t = 0; t < minutes * 60; t++) {
    const city = 0.5 + 0.5 * Math.sin(t / 90 + seed)
    const hitch = rand() < 0.01 ? 18 : 0
    const fps = 58 - city * 14 + (rand() - 0.5) * 4 - hitch * 0.4
    const low = fps - 6 - rand() * 4 - hitch
    vram = Math.min(7400, vram + (rand() - 0.47) * 25)
    lines.push([
      t.toFixed(1), fps.toFixed(1), low.toFixed(1), (fps * 1.9).toFixed(1),
      (88 + city * 9 + (rand() - 0.5) * 4).toFixed(1), (41 + city * 18 + (rand() - 0.5) * 6).toFixed(1),
      (35 + city * 12).toFixed(1), Math.round(vram), 7680, Math.round(11800 + city * 900),
    ].join(','))
  }
  return lines.join('\n') + '\n'
}

export const commands: Record<string, Handler> = {
  list_perf_sessions: () => perfSessions.map(({ name, minutes }) => ({ name, started: Number(name.slice(8, -4)), bytes: minutes * 60 * 60 })),
  read_perf_session: ({ name }) => {
    const found = perfSessions.find(s => s.name === name)
    return found ? perfCsv(found.minutes, found.seed) : ''
  },
  bootstrap: () => {
    emitStartupEvents()
    return {
      platform,
      startupStatus: null,
      firstRun,
      appVersion: '0.7.6',
      systemLanguage: 'en-US',
      config,
      configPath: `${APPDATA}\\launcher-config.json`,
      defaultLaunch,
      singleKeyActions,
      definitions,
      notice: null,
    }
  },
  hardware_info: () => ({
    gpu: 'NVIDIA GeForce RTX 3070',
    arch: 'ampere',
    vendorId: 0x10de,
    vramBytes: 8 * 1024 ** 3,
    logicalCores: 12,
    os: 'Windows',
    driver: '581.57',
  }),
  load_settings: () => settings,
  save_settings: ({ changes }) => {
    for (const [key, value] of Object.entries(changes as Record<string, string>)) {
      if (value === 'default') delete settings[key]
      else settings[key] = value
    }
    settings = { ...settings }
    return settings
  },
  load_bindings: () => ({ source: bindingsSource, bindings, error: null }),
  save_bindings: ({ bindings: next }) => ({ source: bindingsSource, bindings: next, error: null }),
  reset_bindings: () => ({ source: bindingsSource, bindings, error: null }),
  save_config: ok,
  check_path: ok,
  inspect_game_dir: () => '1.0.2.1',
  resolve_game_path: ({ path }) => [path, ''],
  check_setup: () => 'Files and runner found.',
  import_launcher_settings: () => config,
  runtime_status: () => packages,
  install_runtimes: () => packages,
  import_runtime: () => packages,
  open_runtime_folder: ok,
  pc_checks: () => checks,
  pc_fix: () => 'Done.',
  list_mods: () => modList,
  toggle_mod: ok,
  toggle_vise: ok,
  toggle_vise_item: ok,
  check_mods_dir: ({ path }) => path,
  open_mods_folder: ok,
  current_saves: ({ dataDir }) => ({
    dataDir,
    path: `${dataDir}\\saves`,
    slots: 3,
    newest: now - 2 * hour,
    label: 'Vice Beach',
  }),
  find_saves: ({ dataDir }) => [
    { dataDir, label: 'VODKA (this install)', slots: 3, newest: now - 2 * hour, chosen: false },
    { dataDir: 'D:\\Backup\\LARP City\\data', label: 'D:\\Backup\\LARP City', slots: 2, newest: now - 12 * day, chosen: false },
  ],
  preview_save_import: ({ dataDir, source }) => ({
    source, dataDir, slots: 2, newest: now - 12 * day, currentNewest: now - 2 * hour, older: true,
    replacedSlots: [{ profile: 'profile0', title: 'Vice Beach', name: 'slot2' }],
  }),
  import_save_slots: () => ({ slots: 2, files: 14, backupId: '20261217-101500', message: 'Imported 2 save slots.' }),
  backup_saves: ({ dataDir }) => ({ id: '20261217-101500', path: `${dataDir}\\save-backups\\20261217-101500`, created: now, slots: 3, reason: 'Manual backup' }),
  list_save_backups: () => backups,
  restore_saves: () => '20261217-101501',
  open_saves_folder: ok,
  check_update: () => update,
  previous_releases: () => [
    { ...update, latestVersion: '0.7.5', releaseName: 'VODKA 0.7.5', updateAvailable: false },
    { ...update, latestVersion: '0.7.4', releaseName: 'VODKA 0.7.4', updateAvailable: false },
  ],
  install_update: () => update,
  start_process: ok,
  stop_process: ok,
  open_cache: ok,
  open_logs: ok,
  open_link: ok,
  build_diagnostics: () => 'VODKA 0.7.6 diagnostics (preview)',
  create_desktop_shortcut: () => 'created',
  remove_desktop_shortcut: () => 'removed',
  install_compiler_ipc: () => ({ installed: '', recheck: null }),
}
