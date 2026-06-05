import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";

type Phase = "recording" | "transcribing";

export default function RecordingOverlay() {
  const [phase, setPhase] = useState<Phase>("recording");

  useEffect(() => {
    const cleanups: (() => void)[] = [];

    listen("recording-start", () => setPhase("recording")).then((u) => cleanups.push(u));
    listen("transcribing-start", () => setPhase("transcribing")).then((u) => cleanups.push(u));

    return () => cleanups.forEach((u) => u());
  }, []);

  return (
    <div className="overlay-pill">
      <span className={`dot ${phase}`} />
      <span>{phase === "recording" ? "Recording…" : "Transcribing…"}</span>
    </div>
  );
}
