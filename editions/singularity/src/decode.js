// Two local fixtures, each 250 ms of silence. Playback stays muted.
(() => {
  const audio = document.createElement("audio");
  document.body.appendChild(audio);
  audio.muted = true;
  audio.preload = "auto";
  let loaded = false;
  const timer = setTimeout(() => finish(false), 4500);
  const finish = (ok) => {
    clearTimeout(timer);
    audio.onloadeddata = audio.ondurationchange = audio.onended = audio.onerror = null;
    audio.pause();
    audio.removeAttribute("src");
    audio.load();
    audio.remove();
    document.title = "VANTA_RESULT:" + String(ok) + ":" + window.vantaDuration;
  };
  audio.ondurationchange = audio.onloadeddata = (event) => {
    if (event.type === "loadeddata") {
      loaded = audio.readyState >= 2;
      audio.play().catch(() => finish(false));
    }
    const duration = audio.duration;
    window.vantaDuration = String(duration);
  };
  audio.onended = () => {
    window.vantaDuration = String(audio.duration) + ", ended at " + audio.currentTime;
    finish(loaded && Math.abs(audio.duration - 0.25) < 0.01);
  };
  audio.onerror = () => {
    window.vantaDuration = "media-error-" + audio.error?.code;
    finish(false);
  };
  const fixture = "VANTA_AUDIO_FIXTURE";
  if (fixture) {
    audio.src = fixture;
    audio.load();
    return;
  }
  const data = new Uint8Array(4044);
  const view = new DataView(data.buffer);
  for (const [offset, text] of [[0, "RIFF"], [8, "WAVEfmt "], [36, "data"]]) {
    data.set(new TextEncoder().encode(text), offset);
  }
  for (const [offset, value] of [[4, 4036], [16, 16], [24, 8000], [28, 16000], [40, 4000]]) {
    view.setUint32(offset, value, true);
  }
  for (const [offset, value] of [[20, 1], [22, 1], [32, 2], [34, 16]]) {
    view.setUint16(offset, value, true);
  }
  audio.src = "data:audio/wav;base64," + btoa(String.fromCharCode(...data));
  audio.load();
})();
