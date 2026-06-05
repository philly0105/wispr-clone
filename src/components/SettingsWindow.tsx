import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";

interface Config {
  model: string;
  ai_cleanup: boolean;
  ollama_url: string;
}

const MODELS = [
  { value: "tiny",   label: "Tiny",   desc: "~75 MB · Fastest, less accurate" },
  { value: "base",   label: "Base",   desc: "~142 MB · Good balance (recommended)" },
  { value: "small",  label: "Small",  desc: "~466 MB · More accurate, slower" },
  { value: "medium", label: "Medium", desc: "~1.5 GB · Best accuracy" },
];

export default function SettingsWindow() {
  const [config, setConfig] = useState<Config>({
    model: "base",
    ai_cleanup: false,
    ollama_url: "http://localhost:11434",
  });
  const [modelOnDisk, setModelOnDisk] = useState(false);
  const [downloading, setDownloading] = useState(false);
  const [downloadError, setDownloadError] = useState("");
  const [saved, setSaved] = useState(false);

  useEffect(() => {
    invoke<Config>("get_config").then(setConfig);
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
        <kbd>Ctrl + Win</kbd>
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
        <div className="setting-row">
          <div className="setting-label">Ollama URL</div>
          <input
            type="text"
            value={config.ollama_url}
            style={{ width: 200 }}
            onChange={(e) => setConfig({ ...config, ollama_url: e.target.value })}
          />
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
