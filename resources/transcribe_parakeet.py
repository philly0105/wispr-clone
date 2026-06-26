import argparse
import glob
import json
import os
import site
import sys
import wave

# CUDA runtime DLLs installed via pip live under site-packages/nvidia/*/bin.
# Add them to PATH before onnxruntime loads the CUDA provider.
def setup_cuda_dll_path():
    base = os.path.join(site.getusersitepackages(), "nvidia")
    if not os.path.isdir(base):
        return
    bins = glob.glob(os.path.join(base, "*", "bin"))
    if bins:
        os.environ["PATH"] = os.pathsep.join(bins) + os.pathsep + os.environ.get("PATH", "")


setup_cuda_dll_path()

_NVIDIA_CUDA_RUNTIME_PKGS = [
    "nvidia-cublas-cu12",
    "nvidia-cudnn-cu12",
    "nvidia-cuda-runtime-cu12",
    "nvidia-cufft-cu12",
    "nvidia-cusparse-cu12",
    "nvidia-cusolver-cu12",
    "nvidia-curand-cu12",
    "nvidia-nvjitlink-cu12",
]

# Self-bootstrap dependencies on first run
try:
    import numpy as np
    import sherpa_onnx
except ImportError:
    print("Dependencies missing. Installing sherpa-onnx and numpy via pip...", file=sys.stderr)
    import subprocess

    def _pip_install(args):
        subprocess.check_call([sys.executable, "-m", "pip", "install", *args])

    try:
        # Prefer the CUDA wheel on Windows so Parakeet can use the RTX GPU when
        # CUDA 12 + cuDNN runtime DLLs are installed. Falls back to CPU-only.
        if sys.platform == "win32":
            try:
                _pip_install([
                    "sherpa-onnx==1.13.3+cuda12.cudnn9",
                    "numpy",
                    *_NVIDIA_CUDA_RUNTIME_PKGS,
                    "-f",
                    "https://k2-fsa.github.io/sherpa/onnx/cuda.html",
                ])
            except subprocess.CalledProcessError:
                _pip_install(["sherpa-onnx", "numpy"])
        else:
            _pip_install(["sherpa-onnx", "numpy"])
        setup_cuda_dll_path()
        import numpy as np
        import sherpa_onnx
        print("Dependencies installed successfully.", file=sys.stderr)
    except Exception as e:
        print(f"Failed to install dependencies: {e}", file=sys.stderr)
        sys.exit(1)


def read_wave(wave_filename: str):
    """Reads a single-channel, 16-bit mono WAVE file and returns normalized float32 samples."""
    with wave.open(wave_filename, "rb") as f:
        n_channels = f.getnchannels()
        samp_width = f.getsampwidth()
        sample_rate = f.getframerate()

        if n_channels != 1:
            raise ValueError(f"Audio must be single-channel mono (got {n_channels} channels)")
        if samp_width != 2:
            raise ValueError(f"Audio must be 16-bit PCM (got {samp_width * 8}-bit)")

        num_samples = f.getnframes()
        samples = f.readframes(num_samples)

        samples_int16 = np.frombuffer(samples, dtype=np.int16)
        samples_float32 = samples_int16.astype(np.float32) / 32768.0

        return samples_float32, sample_rate


def model_paths(model_dir: str):
    encoder_path = os.path.join(model_dir, "encoder.int8.onnx")
    decoder_path = os.path.join(model_dir, "decoder.int8.onnx")
    joiner_path = os.path.join(model_dir, "joiner.int8.onnx")
    tokens_path = os.path.join(model_dir, "tokens.txt")
    for path in [encoder_path, decoder_path, joiner_path, tokens_path]:
        if not os.path.exists(path):
            raise FileNotFoundError(f"Required model file not found at '{path}'")
    return encoder_path, decoder_path, joiner_path, tokens_path


def _provider_candidates(requested: str):
    if requested == "cpu":
        return ["cpu"]
    version = getattr(sherpa_onnx, "__version__", "")
    has_cuda_wheel = "cuda" in version.lower()
    if requested == "cuda":
        return ["cuda", "cpu"] if has_cuda_wheel else ["cpu"]
    # auto: try GPU when the installed wheel supports it
    return ["cuda", "cpu"] if has_cuda_wheel else ["cpu"]


def load_recognizer(model_dir: str, threads: int, provider: str = "auto"):
    encoder_path, decoder_path, joiner_path, tokens_path = model_paths(model_dir)
    last_error = None
    for candidate in _provider_candidates(provider):
        try:
            recognizer = sherpa_onnx.OfflineRecognizer.from_transducer(
                encoder_path,
                decoder_path,
                joiner_path,
                tokens_path,
                num_threads=threads,
                provider=candidate,
                debug=False,
                decoding_method="greedy_search",
                model_type="nemo_transducer",
            )
            return recognizer, candidate
        except Exception as e:
            last_error = e
            if candidate == "cpu":
                raise
    raise last_error


def transcribe_wav(recognizer, wav_path: str) -> str:
    samples, sample_rate = read_wave(wav_path)
    stream = recognizer.create_stream()
    stream.accept_waveform(sample_rate, samples)
    recognizer.decode_stream(stream)
    return stream.result.text.strip()


def emit(obj):
    print(json.dumps(obj), flush=True)


def run_worker(model_dir: str, threads: int, provider: str):
    try:
        recognizer, active_provider = load_recognizer(model_dir, threads, provider)
    except Exception as e:
        emit({"ok": False, "error": f"Error initializing sherpa-onnx recognizer: {e}"})
        sys.exit(1)

    emit({"status": "ready", "provider": active_provider})

    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        try:
            req = json.loads(line)
        except json.JSONDecodeError as e:
            emit({"ok": False, "error": f"Invalid request JSON: {e}"})
            continue

        cmd = req.get("cmd")
        if cmd == "shutdown":
            break
        if cmd != "transcribe":
            emit({"ok": False, "error": f"Unknown command: {cmd}"})
            continue

        wav = req.get("wav")
        if not wav:
            emit({"ok": False, "error": "Missing wav path"})
            continue

        try:
            text = transcribe_wav(recognizer, wav)
            emit({"ok": True, "text": text})
        except Exception as e:
            emit({"ok": False, "error": str(e)})


def run_once(model_dir: str, wav_path: str, threads: int, provider: str):
    try:
        recognizer, _ = load_recognizer(model_dir, threads, provider)
        print(transcribe_wav(recognizer, wav_path))
    except Exception as e:
        print(f"Error: {e}", file=sys.stderr)
        sys.exit(1)


def main():
    parser = argparse.ArgumentParser(description="NVIDIA Parakeet TDT v3 Offline Transcriber")
    parser.add_argument("--worker", action="store_true", help="Run as a persistent worker (JSON lines on stdin/stdout)")
    parser.add_argument("--wav", help="Path to the input WAV file (one-shot mode)")
    parser.add_argument("--model_dir", required=True, help="Path to the directory containing Parakeet model files")
    default_threads = min(max(os.cpu_count() or 4, 2), 8)
    parser.add_argument("--threads", type=int, default=default_threads, help="Number of threads for inference")
    parser.add_argument(
        "--provider",
        choices=["auto", "cpu", "cuda"],
        default="auto",
        help="ONNX Runtime provider (auto tries CUDA then CPU)",
    )
    args = parser.parse_args()

    if args.worker:
        run_worker(args.model_dir, args.threads, args.provider)
    elif args.wav:
        run_once(args.model_dir, args.wav, args.threads, args.provider)
    else:
        parser.error("Either --worker or --wav is required")


if __name__ == "__main__":
    main()