"""Trial only: moreader's decoder, features and `tract` against ffmpeg, torch and ONNX Runtime."""

import pathlib
import subprocess
import sys
import time

import numpy as np
import onnxruntime
import torch
import torchaudio

data, dump, audio, lang = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2]), sys.argv[3], sys.argv[4]
decoded = np.fromfile(dump / "decoded.f32", np.float32)
ffmpeg = np.frombuffer(
    subprocess.run(
        ["ffmpeg", "-loglevel", "error", "-i", audio, "-f", "f32le", "-ac", "1", "-ar", "16000", "-"],
        check=True,
        capture_output=True,
    ).stdout,
    np.float32,
)
# The two decoders may differ by the encoder's delay: find it.
a = decoded[160_000:320_000]
lags = range(-2500, 2501)
best = max(lags, key=lambda l: float(np.dot(a, ffmpeg[160_000 + l : 320_000 + l])))
b = ffmpeg[160_000 + best : 320_000 + best]
snr = 10 * np.log10((b**2).sum() / (((a - b) ** 2).sum() + 1e-20))
print(f"{audio}: {len(decoded)} samples vs ffmpeg {len(ffmpeg)}, lag {best}, SNR {snr:.1f} dB")

samples = torch.from_numpy(decoded[:544_000].copy())
x = torch.cat([samples[:1], samples[1:] - 0.97 * samples[:-1]])
spec = torch.stft(
    x,
    512,
    hop_length=160,
    win_length=320,
    window=torch.hann_window(320, periodic=False),
    center=True,
    pad_mode="constant",
    return_complex=True,
)
fb = torchaudio.functional.melscale_fbanks(257, 0, 8000, 64, 16000, norm="slaney", mel_scale="slaney")
mel = torch.log(fb.T @ spec.abs() ** 2 + 2**-24)
mel = (mel - mel.mean(1, keepdim=True)) / (mel.std(1, keepdim=True) + 1e-5)
frames = mel.shape[1]
ours = np.fromfile(dump / "mel.f32", np.float32).reshape(64, -1)
print(f"mel: {ours.shape} vs {tuple(mel.shape)}, largest difference {np.abs(ours - mel.numpy()).max():.5f}")

options = onnxruntime.SessionOptions()
options.intra_op_num_threads = 1
session = onnxruntime.InferenceSession(str(data / lang / "model.onnx"), options)
padded = np.zeros((1, 64, 3408), np.float32)
padded[0, :, :frames] = ours
start = time.time()
ort = session.run(None, {"audio_signal": padded})[0][0]
took = time.time() - start
tract = np.fromfile(dump / "logprobs.f32", np.float32).reshape(ort.shape)
print(
    f"tract vs onnxruntime: largest difference {np.abs(ort - tract).max():.5f}, "
    f"same best letter {100 * (ort.argmax(1) == tract.argmax(1)).mean():.2f}%; onnxruntime 1 thread {took:.2f} s for 34 s"
)
vocab = [line.rsplit(" ", 1)[0].replace("▁", " ") for line in (data / lang / "vocab.txt").read_text().splitlines()]
text, last = "", -1
for c in tract.argmax(1):
    if c != last and c != len(vocab) - 1:
        text += vocab[c]
    last = c
print("heard:", text[:300])
