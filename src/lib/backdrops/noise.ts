let texels: Uint8Array<ArrayBuffer> | undefined;

// The same seed keeps the gallery, live scene and offline frame in sync.
function noiseField() {
  const data = new Uint8Array(256 * 256 * 4);
  let seed = 0x5e1e;
  for (let i = 0; i < data.length; i++) {
    seed ^= seed << 13;
    seed ^= seed >>> 17;
    seed ^= seed << 5;
    data[i] = seed >>> 24;
  }
  return data;
}

export function bindNoise(gl: WebGLRenderingContext) {
  const texture = gl.createTexture();
  if (!texture) return false;

  // A single linear sample replaces four hash calculations per octave.
  gl.bindTexture(gl.TEXTURE_2D, texture);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
  texels ??= noiseField();
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 256, 256, 0, gl.RGBA, gl.UNSIGNED_BYTE, texels);
  return true;
}
