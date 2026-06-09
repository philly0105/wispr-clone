import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";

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
}

const MODELS = [
  { value: "tiny",        label: "Tiny",        desc: "75 MB · Fastest, lowest accuracy" },
  { value: "base",        label: "Base",        desc: "142 MB · Fast, good balance (recommended)" },
  { value: "small",       label: "Small",       desc: "466 MB · Slower, more accurate" },
  { value: "medium-q5_0", label: "Medium Lite", desc: "539 MB · Quantized medium — near-full accuracy, faster" },
  { value: "medium",      label: "Medium",      desc: "1.5 GB · Slowest, best accuracy" },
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

export default function SettingsWindow() {
  const [config, setConfig] = useState<Config>({
    model: "base",
    ai_cleanup: false,
    ollama_url: "http://localhost:11434",
    input_device: null,
    language: "en",
    ollama_model: "llama3.2",
    replacements: [],
  });
  const [inputDevices, setInputDevices] = useState<string[]>([]);
  const [modelOnDisk, setModelOnDisk] = useState(false);
  const [downloading, setDownloading] = useState(false);
  const [downloadError, setDownloadError] = useState("");
  const [saved, setSaved] = useState(false);

  useEffect(() => {
    invoke<Config>("get_config").then(setConfig);
    invoke<string[]>("list_input_devices").then(setInputDevices);
  }, []);

  useEffect(() => {
    invoke<boolean>("check_model_exists", { model: config.model })
      .then(setModelOnDisk);
  }, [config.model]);

  async function handleSave() {
    await invoke("save_config", { config });
    setSaved(true);
    setTimeout(() => setSaved(false), 2000);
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
    } catch (e) {
      setDownloadError(String(e));
    } finally {
      setDownloading(false);
    }
  }

  const selectedModel = MODELS.find((m) => m.value === config.model);

  return (
    <div className="settings">
      <h1>Wispr Clone</h1>

      <div className="setting-row">
        <div>
          <div className="setting-label">Hotkey</div>
          <div className="setting-desc">Hold to record</div>
        </div>
        <kbd>Ctrl + Shift + Space</kbd>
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

      <div className="setting-row save-row">
        <div />
        <button className={saved ? "saved" : ""} onClick={handleSave}>
          {saved ? "Saved!" : "Save Settings"}
        </button>
      </div>
    </div>
  );
}
