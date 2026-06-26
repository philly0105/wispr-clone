import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useState } from "react";

interface Replacement {
  from: string;
  to: string;
}

interface Config {
  model: string;
  ai_cleanup: boolean;
  ollama_url: string;
  input_device: string | null;
  language: string;
  ollama_model: string;
  replacements: Replacement[];
  toggle_shortcut: boolean;
  shortcut: string;
  launch_at_login: boolean;
}

interface ModelInfo {
  id: string;
  label: string;
  installed: boolean;
  size_bytes: number;
  active: boolean;
  speed: number;
  accuracy: number;
}

interface HistoryEntry {
  id: string;
  text: string;
  created_at: number;
  duration_ms: number;
}

function formatBytes(bytes: number): string {
  if (bytes === 0) return "—";
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(0)} KB`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

function formatTime(ms: number): string {
  return new Date(ms).toLocaleString(undefined, {
    month: "short",
    day: "numeric",
    hour: "numeric",
    minute: "2-digit",
  });
}

function RatingBar({ value, label }: { value: number; label: string }) {
  return (
    <span className="rating-cell" title={label}>
      <span className="rating-label">{label}</span>
      <span className="rating-bar">
        {Array.from({ length: 5 }, (_, i) => (
          <span key={i} className={`rating-dot ${i < value ? "on" : ""}`} />
        ))}
      </span>
    </span>
  );
}

const MODELS = [
  { value: "tiny",        label: "Tiny",        desc: "75 MB · Fastest, lowest accuracy" },
  { value: "base",        label: "Base",        desc: "142 MB · Fast, good balance (recommended)" },
  { value: "small",       label: "Small",       desc: "466 MB · Slower, more accurate" },
  { value: "medium-q5_0", label: "Medium Lite", desc: "539 MB · Quantized medium — near-full accuracy, faster" },
  { value: "medium",      label: "Medium",      desc: "1.5 GB · Slowest, best accuracy" },
  { value: "parakeet-tdt-v3", label: "NVIDIA Parakeet v3", desc: "600 MB · Ultra-fast Conformer-TDT, multilingual ASR" },
];

const LANGUAGES = [
  { value: "auto", label: "Auto-detect" },
  { value: "en",   label: "English" },
  { value: "es",   label: "Spanish" },
  { value: "fr",   label: "French" },
  { value: "de",   label: "German" },
  { value: "it",   label: "Italian" },
  { value: "pt",   label: "Portuguese" },
  { value: "nl",   label: "Dutch" },
  { value: "ja",   label: "Japanese" },
  { value: "zh",   label: "Chinese" },
];

function getTauriKeyName(code: string): string {
  if (code.startsWith("Key")) {
    return code.slice(3).toLowerCase();
  }
  if (code.startsWith("Digit")) {
    return code.slice(5).toLowerCase();
  }
  if (code.startsWith("NumpadDigit")) {
    return code.slice(11).toLowerCase();
  }
  if (code.startsWith("F") && code.length > 1) {
    return code.toLowerCase();
  }
  switch (code) {
    case "Space": return "space";
    case "CapsLock": return "capslock";
    case "ArrowUp": return "arrowup";
    case "ArrowDown": return "arrowdown";
    case "ArrowLeft": return "arrowleft";
    case "ArrowRight": return "arrowright";
    case "Enter": return "enter";
    case "Escape": return "escape";
    case "Backspace": return "backspace";
    case "Tab": return "tab";
    case "Comma": return "comma";
    case "Period": return "period";
    case "Slash": return "slash";
    case "Backslash": return "backslash";
    case "Minus": return "minus";
    case "Equal": return "equal";
    case "Semicolon": return "semicolon";
    case "Quote": return "quote";
    case "Backquote": return "backquote";
    case "BracketLeft": return "bracketleft";
    case "BracketRight": return "bracketright";
    case "PageUp": return "pageup";
    case "PageDown": return "pagedown";
    case "Home": return "home";
    case "End": return "end";
    case "Insert": return "insert";
    case "Delete": return "delete";
    default: return code.toLowerCase();
  }
}

export default function SettingsWindow() {
  const [config, setConfig] = useState<Config>({
    model: "base",
    ai_cleanup: false,
    ollama_url: "http://localhost:11434",
    input_device: null,
    language: "en",
    ollama_model: "llama3.2",
    replacements: [],
    toggle_shortcut: false,
    shortcut: "ctrl+shift+space",
    launch_at_login: false,
  });
  const [inputDevices, setInputDevices] = useState<string[]>([]);
  const [modelOnDisk, setModelOnDisk] = useState(false);
  const [models, setModels] = useState<ModelInfo[]>([]);
  const [diskUsage, setDiskUsage] = useState(0);
  const [history, setHistory] = useState<HistoryEntry[]>([]);
  const [downloading, setDownloading] = useState(false);
  const [downloadError, setDownloadError] = useState("");
  const [saved, setSaved] = useState(false);
  const [errorMessage, setErrorMessage] = useState("");
  const [isRecordingHotkey, setIsRecordingHotkey] = useState(false);

  const refreshModels = useCallback(() => {
    invoke<ModelInfo[]>("list_models").then(setModels);
    invoke<number>("get_models_disk_usage").then(setDiskUsage);
    invoke<boolean>("check_model_exists", { model: config.model }).then(setModelOnDisk);
  }, [config.model]);

  const refreshHistory = useCallback(() => {
    invoke<HistoryEntry[]>("get_history").then(setHistory);
  }, []);

  useEffect(() => {
    invoke<Config>("get_config").then(setConfig);
    invoke<string[]>("list_input_devices").then(setInputDevices);
    refreshHistory();
  }, [refreshHistory]);

  useEffect(() => {
    refreshModels();
  }, [refreshModels]);

  useEffect(() => {
    const cleanups: (() => void)[] = [];
    listen("history-updated", () => refreshHistory()).then((u) => cleanups.push(u));
    listen("models-updated", () => refreshModels()).then((u) => cleanups.push(u));
    return () => cleanups.forEach((u) => u());
  }, [refreshHistory, refreshModels]);

  useEffect(() => {
    invoke<boolean>("check_model_exists", { model: config.model })
      .then(setModelOnDisk);
  }, [config.model]);

  useEffect(() => {
    if (!isRecordingHotkey) return;

    function handleKeyDown(e: KeyboardEvent) {
      e.preventDefault();
      e.stopPropagation();

      if (e.key === "Escape") {
        setIsRecordingHotkey(false);
        return;
      }

      const modifiers: string[] = [];
      if (e.ctrlKey) modifiers.push("ctrl");
      if (e.altKey) modifiers.push("alt");
      if (e.shiftKey) modifiers.push("shift");
      if (e.metaKey) modifiers.push("super");

      const code = e.code;
      const isModifierOnly = [
        "ControlLeft", "ControlRight",
        "ShiftLeft", "ShiftRight",
        "AltLeft", "AltRight",
        "MetaLeft", "MetaRight"
      ].includes(code);

      if (!isModifierOnly) {
        const key = getTauriKeyName(code);
        const parts = [...modifiers, key];
        const shortcutStr = parts.join("+");
        setConfig((prev) => ({ ...prev, shortcut: shortcutStr }));
        setIsRecordingHotkey(false);
      }
    }

    window.addEventListener("keydown", handleKeyDown, true);
    return () => {
      window.removeEventListener("keydown", handleKeyDown, true);
    };
  }, [isRecordingHotkey]);

  async function handleSave() {
    setErrorMessage("");
    try {
      await invoke("save_config", { config });
      setSaved(true);
      setTimeout(() => setSaved(false), 2000);
    } catch (e) {
      setErrorMessage(String(e));
    }
  }

  function addReplacement() {
    setConfig({ ...config, replacements: [...config.replacements, { from: "", to: "" }] });
  }

  function updateReplacement(i: number, field: keyof Replacement, value: string) {
    setConfig({
      ...config,
      replacements: config.replacements.map((r, idx) =>
        idx === i ? { ...r, [field]: value } : r
      ),
    });
  }

  function removeReplacement(i: number) {
    setConfig({
      ...config,
      replacements: config.replacements.filter((_, idx) => idx !== i),
    });
  }

  async function handleDownload() {
    setDownloading(true);
    setDownloadError("");
    try {
      await invoke("download_model", { model: config.model });
      setModelOnDisk(true);
      refreshModels();
    } catch (e) {
      setDownloadError(String(e));
    } finally {
      setDownloading(false);
    }
  }

  async function handleDeleteModel(modelId: string) {
    setErrorMessage("");
    try {
      await invoke("delete_model", { model: modelId });
      refreshModels();
    } catch (e) {
      setErrorMessage(String(e));
    }
  }

  async function handleCopyHistory(text: string) {
    await invoke("copy_to_clipboard", { text });
  }

  async function handleRepaste(text: string) {
    await invoke("repaste_text", { text });
  }

  async function handleDeleteHistory(id: string) {
    await invoke("delete_history_entry", { id });
  }

  async function handleClearHistory() {
    await invoke("clear_history");
  }

  const selectedModel = MODELS.find((m) => m.value === config.model);

  return (
    <div className="settings">
      <h1>Wispr Clone</h1>

      <div className="setting-row">
        <div>
          <div className="setting-label">Hotkey</div>
          <div className="setting-desc">{config.toggle_shortcut ? "Toggle to record" : "Hold to record"}</div>
        </div>
        <kbd>{config.shortcut || "ctrl+shift+space"}</kbd>
      </div>

      <div className="setting-row">
        <div>
          <div className="setting-label">Customize Shortcut</div>
          <div className="setting-desc">{isRecordingHotkey ? "Press key combination..." : "Click button and press your new keys"}</div>
        </div>
        <button
          onClick={() => setIsRecordingHotkey(true)}
          style={{
            minWidth: 180,
            padding: "6px 12px",
            border: isRecordingHotkey ? "2px solid #ff4d4f" : "1px solid #444",
            backgroundColor: isRecordingHotkey ? "#4a151b" : "#222",
            color: "#fff",
            borderRadius: 4,
            cursor: "pointer",
            fontWeight: "bold",
            textAlign: "center"
          }}
        >
          {isRecordingHotkey ? "Press keys... (Esc to cancel)" : config.shortcut || "Record Shortcut"}
        </button>
      </div>

      <div className="setting-row">
        <div>
          <div className="setting-label">Toggle Hotkey Mode</div>
          <div className="setting-desc">Press once to start, press again to stop (no need to hold)</div>
        </div>
        <label className="toggle">
          <input
            type="checkbox"
            checked={config.toggle_shortcut}
            onChange={(e) => setConfig({ ...config, toggle_shortcut: e.target.checked })}
          />
          <span className="slider" />
        </label>
      </div>

      <div className="setting-row">
        <div>
          <div className="setting-label">Microphone</div>
          <div className="setting-desc">Audio input device</div>
        </div>
        <select
          value={config.input_device ?? ""}
          onChange={(e) =>
            setConfig({
              ...config,
              input_device: e.target.value === "" ? null : e.target.value,
            })
          }
        >
          <option value="">System Default</option>
          {inputDevices.map((d) => (
            <option key={d} value={d}>{d}</option>
          ))}
        </select>
      </div>

      <div className="setting-row">
        <div>
          <div className="setting-label">Language</div>
          <div className="setting-desc">Spoken language for transcription</div>
        </div>
        <select
          value={config.language}
          onChange={(e) => setConfig({ ...config, language: e.target.value })}
        >
          {LANGUAGES.map((l) => (
            <option key={l.value} value={l.value}>{l.label}</option>
          ))}
        </select>
      </div>

      <div className="setting-row">
        <div>
          <div className="setting-label">Whisper Model</div>
          <div className="setting-desc">{selectedModel?.desc}</div>
        </div>
        <select
          value={config.model}
          onChange={(e) => setConfig({ ...config, model: e.target.value })}
        >
          {MODELS.map((m) => (
            <option key={m.value} value={m.value}>{m.label}</option>
          ))}
        </select>
      </div>

      {!modelOnDisk && (
        <div className="setting-row">
          <div>
            <div className="warning">Model not downloaded</div>
            {downloadError && <div className="warning" style={{ marginTop: 4 }}>{downloadError}</div>}
          </div>
          <button onClick={handleDownload} disabled={downloading}>
            {downloading ? "Downloading…" : "Download"}
          </button>
        </div>
      )}

      <div className="section-header">
        <div className="setting-label">Model Storage</div>
        <div className="setting-desc">{formatBytes(diskUsage)} used on disk</div>
      </div>

      <div className="model-table">
        <div className="model-table-head">
          <span>Model</span>
          <span>Size</span>
          <span>Speed</span>
          <span>Accuracy</span>
          <span />
        </div>
        {models.map((m) => (
          <div key={m.id} className={`model-table-row ${m.active ? "active" : ""} ${!m.installed ? "missing" : ""}`}>
            <span className="model-name">
              {m.label}
              {m.active && <span className="active-badge">active</span>}
            </span>
            <span>{formatBytes(m.size_bytes)}</span>
            <RatingBar value={m.speed} label="Speed" />
            <RatingBar value={m.accuracy} label="Accuracy" />
            <span>
              {m.installed && !m.active && (
                <button className="btn-small btn-danger" onClick={() => handleDeleteModel(m.id)}>
                  Delete
                </button>
              )}
            </span>
          </div>
        ))}
      </div>

      <div className="section-header">
        <div>
          <div className="setting-label">Dictation History</div>
          <div className="setting-desc">Last {history.length} transcripts · also in tray menu</div>
        </div>
        {history.length > 0 && (
          <button className="btn-small" onClick={handleClearHistory}>Clear All</button>
        )}
      </div>

      {history.length === 0 ? (
        <div className="history-empty">No dictations yet. Hold your hotkey and speak.</div>
      ) : (
        <div className="history-list">
          {history.map((entry) => (
            <div key={entry.id} className="history-item">
              <div className="history-meta">
                <span>{formatTime(entry.created_at)}</span>
                <span>{(entry.duration_ms / 1000).toFixed(1)}s recorded</span>
              </div>
              <div className="history-text">{entry.text}</div>
              <div className="history-actions">
                <button className="btn-small" onClick={() => handleCopyHistory(entry.text)}>Copy</button>
                <button className="btn-small" onClick={() => handleRepaste(entry.text)}>Re-paste</button>
                <button className="btn-small btn-danger" onClick={() => handleDeleteHistory(entry.id)}>Delete</button>
              </div>
            </div>
          ))}
        </div>
      )}

      <div className="setting-row">
        <div>
          <div className="setting-label">AI Cleanup</div>
          <div className="setting-desc">Fix grammar via local Ollama model</div>
        </div>
        <label className="toggle">
          <input
            type="checkbox"
            checked={config.ai_cleanup}
            onChange={(e) => setConfig({ ...config, ai_cleanup: e.target.checked })}
          />
          <span className="slider" />
        </label>
      </div>

      {config.ai_cleanup && (
        <>
          <div className="setting-row">
            <div className="setting-label">Ollama URL</div>
            <input
              type="text"
              value={config.ollama_url}
              style={{ width: 200 }}
              onChange={(e) => setConfig({ ...config, ollama_url: e.target.value })}
            />
          </div>
          <div className="setting-row">
            <div className="setting-label">Ollama Model</div>
            <input
              type="text"
              value={config.ollama_model}
              style={{ width: 200 }}
              onChange={(e) => setConfig({ ...config, ollama_model: e.target.value })}
            />
          </div>
        </>
      )}

      <div className="setting-row">
        <div>
          <div className="setting-label">Text Replacements</div>
          <div className="setting-desc">Swap spoken phrases for custom text</div>
        </div>
        <button onClick={addReplacement}>Add</button>
      </div>

      {config.replacements.map((r, i) => (
        <div className="replacement-row" key={i}>
          <input
            type="text"
            placeholder="when I say…"
            value={r.from}
            onChange={(e) => updateReplacement(i, "from", e.target.value)}
          />
          <span className="repl-arrow">→</span>
          <input
            type="text"
            placeholder="type this"
            value={r.to}
            onChange={(e) => updateReplacement(i, "to", e.target.value)}
          />
          <button className="repl-remove" onClick={() => removeReplacement(i)} title="Remove">
            ×
          </button>
        </div>
      ))}

      <div className="setting-row">
        <div>
          <div className="setting-label">Launch at Login</div>
          <div className="setting-desc">Start Wispr Clone when Windows signs in</div>
        </div>
        <label className="toggle">
          <input
            type="checkbox"
            checked={config.launch_at_login}
            onChange={(e) => setConfig({ ...config, launch_at_login: e.target.checked })}
          />
          <span className="slider" />
        </label>
      </div>

      {errorMessage && (
        <div className="setting-row" style={{ justifyContent: "flex-end", padding: "0 20px" }}>
          <div style={{ color: "#ff4d4f", fontSize: 13 }}>
            {errorMessage}
          </div>
        </div>
      )}

      <div className="setting-row save-row">
        <div />
        <button className={saved ? "saved" : ""} onClick={handleSave}>
          {saved ? "Saved!" : "Save Settings"}
        </button>
      </div>
    </div>
  );
}
