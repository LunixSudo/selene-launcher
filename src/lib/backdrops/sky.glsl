// Screen coordinates keep the horizon fixed. Distances are measured in window heights.
vec2 at(vec2 uv, vec2 center) {
  return (uv - center) * vec2(u_resolution.x / u_resolution.y, 1.0);
}

float edge(float d) {
  float pixel = 0.8 / u_resolution.y;
  return 1.0 - smoothstep(-pixel, pixel, d);
}

float glow(float distance, float width) {
  float r = distance / width;
  return 1.0 / (1.0 + r * r);
}

// One candidate per cell. Faint stars have a soft core, only the brightest get a cross.
float starfield(vec2 p, float density, float seed) {
  vec2 grid = p * density;
  vec4 cell = field(floor(grid) + seed);
  float id = cell.r;
  vec2 delta = fract(grid) - 0.5 - (cell.gb - 0.5) * 0.78;
  float width = density * max(0.00138, 1.0 / u_resolution.y) * (0.82 + 0.62 * id * id);
  vec2 d = abs(delta) / width;
  float r = dot(d, d);
  float flicker = 0.83 + 0.17 * sin(u_time * (0.65 + id) + cell.a * 20.0);
  float bright = smoothstep(0.94, 1.0, id);
  float shine = exp(-r * 2.25) + bright * (0.20 / (0.6 + r)
    + 0.17 * exp(-min(d.x, d.y) * 6.0 - max(d.x, d.y) * 0.6));
  return shine * flicker * smoothstep(0.45, 0.99, id);
}

float ridge(float x, float seed) {
  float y = noise(vec2(x * 3.0, seed)) * 0.13
    + noise(vec2(x * 12.0, seed)) * 0.058;
  y += noise(vec2(x * 39.0, seed)) * 0.019 + noise(vec2(x * 120.0, seed)) * 0.007;
  return y;
}

void landscape(vec3 color, vec2 uv) {
  // Leave the title bar and the page heading quiet, even under a bright sky.
  vec3 shade = mix(vec3(0.028, 0.038, 0.105), vec3(0.93, 0.94, 0.99), u_light);
  float top = smoothstep(0.70, 1.0, uv.y);
  float vignette = 0.14 * dot(uv - 0.5, uv - 0.5);
  color = mix(color, shade, 0.62 * top + vignette);
  float alpha = mix(0.93, 1.0, u_background.a);
  float grain = (hash(gl_FragCoord.xy) - 0.5) / 255.0;
  gl_FragColor = vec4(clamp(color + grain, 0.0, 1.0) * alpha, alpha);
}
