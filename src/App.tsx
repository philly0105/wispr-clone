import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { useEffect } from "react";
import RecordingOverlay from "./components/RecordingOverlay";
import SettingsWindow from "./components/SettingsWindow";

const label = getCurrentWebviewWindow().label;

function OverlayRoot() {
  useEffect(() => {
    document.documentElement.classList.add("overlay-root");
    return () => document.documentElement.classList.remove("overlay-root");
  }, []);

  return (
    <div className="overlay-window">
      <RecordingOverlay />
    </div>
  );
}

export default function App() {
  if (label === "overlay") {
    return <OverlayRoot />;
  }
  if (label === "settings") return <SettingsWindow />;
  return null;
}
