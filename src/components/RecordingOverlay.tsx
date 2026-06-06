import { listen } from "@tauri-apps/api/event";
import { useEffect, useRef, useState } from "react";

type Phase = "recording" | "transcribing" | "error";

export default function RecordingOverlay() {
  const [phase, setPhase] = useState<Phase>("recording");
  const [errorMsg, setErrorMsg] = useState("");
  const [fallbackDevice, setFallbackDevice] = useState<string | null>(null);
  const fallbackTimer = useRef<ReturnType<typeof setTimeout> | null>(null);

  useEffect(() => {
    const cleanups: (() => void)[] = [];

    listen("recording-start", () => { setPhase("recording"); setFallbackDevice(null); }).then((u) => cleanups.push(u));
    listen("transcribing-start", () => setPhase("transcribing")).then((u) => cleanups.push(u));
    listen<string>("recording-error", (e) => {
      setErrorMsg(e.payload);
      setPhase("error");
    }).then((u) => cleanups.push(u));
    listen<string>("device-fallback", (e) => {
      if (fallbackTimer.current) clearTimeout(fallbackTimer.current);
      setFallbackDevice(e.payload || "Selected device");
      fallbackTimer.current = setTimeout(() => setFallbackDevice(null), 3000);
    }).then((u) => cleanups.push(u));

    return () => {
      cleanups.forEach((u) => u());
      if (fallbackTimer.current) clearTimeout(fallbackTimer.current);
    };
  }, []);

  return (
    <div className="overlay-pill">
      <span className={`dot ${phase === "error" ? "recording" : phase}`} />
      <span>
        {phase === "error"
          ? (errorMsg || "Microphone error")
          : fallbackDevice
          ? `${fallbackDevice} unavailable, using default`
          : phase === "recording"
          ? "Recording…"
          : "Transcribing…"}
      </span>
    </div>
  );
}
