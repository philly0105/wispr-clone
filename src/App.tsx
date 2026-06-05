import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import RecordingOverlay from "./components/RecordingOverlay";
import SettingsWindow from "./components/SettingsWindow";

const label = getCurrentWebviewWindow().label;

export default function App() {
  if (label === "overlay") return <RecordingOverlay />;
  if (label === "settings") return <SettingsWindow />;
  return null;
}
