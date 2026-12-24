const vec2 moon = vec2(0.695, 0.656);

vec3 moonlight(vec3 sky, vec2 uv) {
  vec2 p = at(uv, moon);
  float radius = length(p);
  float outer = radius - 0.061;
  float inner = 0.056 - length(p - vec2(0.022, 0.017));
  float crescent = max(outer, inner);
  float warm = smoothstep(-0.06, 0.05, p.y);
  vec3 ivory = mix(vec3(1.0, 0.834, 0.521), vec3(1.0, 1.0, 0.913), warm);
  float rim = 1.0 - smoothstep(-0.02, 0.06, p.x + p.y);
  float halo = 0.14 * glow(radius, 0.108) + 0.13 * rim * glow(crescent, 0.011);
  sky += vec3(0.95, 0.863, 0.465) * halo * (1.0 - 0.76 * u_light);
  vec2 star = p - vec2(0.047, 0.036);
  float glint = 0.009 + 0.002 * sin(u_time * 0.888);
  sky = mix(sky, vec3(1.0, 0.972, 0.782), sparkle(star, glint));
  return mix(sky, ivory, edge(crescent));
}

vec3 inlet(vec3 color, vec2 uv, float t, vec3 lights, vec3 intensity) {
  vec3 deep = mix(vec3(0.037, 0.058, 0.165), vec3(0.092, 0.311, 0.491), u_light);
  vec3 shoal = mix(vec3(0.057, 0.33, 0.401), vec3(0.39, 0.76, 0.857), u_light);
  vec3 rim = mix(vec3(0.38, 0.98, 0.933), vec3(0.90, 1.0, 1.0), u_light);
  vec3 gold = mix(vec3(0.90, 0.69, 0.315), vec3(0.91, 0.54, 0.21), u_light);
  for (int i = 0; i < 4; i++) {
    float layer = float(i);
    float phase = uv.x * (7.4 + 0.7 * layer) + 2.4 * layer - t * (0.76 + 0.18 * layer);
    float swell = sin(phase) + 0.26 * cos(phase * 2.0 + 0.38 * t);
    float crest = 0.334 - 0.085 * layer + (0.011 + layer * 0.009) * swell;
    float d = uv.y - crest;

    float drift = (0.002 + 0.006 * layer) * sin(t + 2.5 * layer);
    float width = 0.020 + 0.012 * layer;
    vec4 dx = (uv.x + drift - vec4(lights, moon.x)) / width;
    vec4 reflection = 1.0 / (1.0 + dx * dx);
    vec3 shine = gold * dot(intensity, reflection.xyz) + vec3(0.246, 0.29, 0.26) * reflection.w;
    vec3 sea = mix(deep, shoal, 0.85 - layer * 0.22 + 0.58 * d);
    sea += shine * (0.33 - layer * 0.053) * glow(d, 0.066);
    color = mix(color, sea, edge(d));
    color += rim * line(d, 0.0012) * (0.22 + 0.10 * cos(phase + t * 1.3));
    color += shine * line(d, 0.0026) * (0.97 - layer * 0.12);
  }
  return color;
}

vec3 firefly(vec3 color, vec2 p, float scale, float pulse, float tilt) {
  float r = length(p);
  float w = scale * pulse;
  vec3 honey = mix(vec3(0.895, 0.954, 0.258), vec3(1.0, 0.60, 0.08), u_light);
  float halo = 0.21 * glow(r, 3.8 * w) + 1.15 * glow(r, 0.60 * w);
  color += honey * (1.0 - 0.78 * u_light) * halo;
  if (r > 2.0 * scale) return color;

  vec2 q = mat2(cos(tilt), sin(tilt), -sin(tilt), cos(tilt)) * p / scale;
  float beat = 0.78 + 0.18 * sin(9.4 * u_time + 9.0 * tilt);
  vec2 lobe = vec2(abs(q.x), q.y) - vec2(0.66 * beat, 0.80);
  vec2 wing = mat2(0.72, -0.694, 0.694, 0.72) * lobe;
  float shape = length(wing * vec2(1.43, 3.70)) - 1.0;
  color = mix(color, vec3(1.0, 0.955, 0.737), 0.91 * edge(shape * scale * 0.42));
  color = mix(color, vec3(1.0, 0.642, 0.163), u_light * edge(r - w * 0.60));
  return mix(color, vec3(1.0, 0.99, 0.82), edge(r - w * 0.49));
}

vec3 sparks(vec2 p, float t) {
  vec2 grid = p * 6.5 + vec2(9.0, 2.0);
  vec4 lamp = field(floor(grid) + 17.0);
  vec2 d = fract(grid) - 0.5 - (lamp.rg - 0.5) * 0.48;
  d += 0.137 * sin(lamp.ab * 25.0 + vec2(1.4 * t, 1.61 * t));
  float lit = smoothstep(0.19, 0.93, lamp.a);
  float flash = 0.61 + 0.39 * sin(17.0 * lamp.g + t * 3.42);
  float size = (0.006 + 0.021 * lamp.b) * flash;
  float r = length(d);
  float light = 0.22 * glow(r, 2.4 * size) + 0.90 * glow(r, size);
  return vec3(1.0, 0.786, 0.239) * lit * light * (1.0 - smoothstep(0.08, 0.117, r));
}

vec3 hills(vec2 uv, float t) {
  float x = uv.x;
  vec3 night = mix(vec3(0.032, 0.026, 0.148), vec3(0.264, 0.521, 0.804), u_light);
  vec3 dusk = mix(vec3(0.056, 0.44, 0.525), vec3(1.0, 0.768, 0.617), u_light);
  vec3 sky = mix(dusk, night, smoothstep(0.31, 0.94, uv.y));
  sky += u_accent * 0.12 * glow(uv.y - 0.64, 0.139);
  float veil = 0.64 + 0.14 * cos(x * 3.0 - 0.39 + 0.15 * sin(t * 0.333));
  sky += vec3(0.023, 0.115, 0.112) * (1.0 - u_light) * glow(uv.y - veil, 0.106);
  sky += vec3(0.318, 0.351, 0.10) * (1.0 - 0.89 * u_light) * glow(uv.y - 0.387, 0.095);

  vec2 p = at(uv, vec2(0.49, 0.3));
  sky += starfield(p, 9.1, 25.0) * 0.54;
  sky = moonlight(sky, uv);
  vec3 bank = mix(vec3(0.091, 0.281, 0.379), vec3(0.518, 0.689, 0.747), u_light);
  vec3 shore = mix(vec3(0.049, 0.097, 0.213), vec3(0.284, 0.468, 0.659), u_light);
  float farHill = 0.452 + 0.061 * cos(5.36 * x + 0.95) + 0.026 * sin(13.45 * x);
  float nearHill = 0.390 + 0.052 * cos(5.29 * x - 0.49) + 0.017 * cos(13.2 * x + 2.2);
  vec3 color = mix(sky, bank, edge(uv.y - farHill));
  color = mix(color, shore, edge(uv.y - nearHill));
  float distanceToMoon = length(at(uv, moon));
  float haze = (1.0 - smoothstep(0.51, 0.82, uv.y)) * smoothstep(0.069, 0.144, distanceToMoon);
  return color + sparks(p, t) * haze;
}

void main() {
  vec2 uv = gl_FragCoord.xy / u_resolution;
  float t = u_time * 0.211 + 0.1;
  vec3 path = t * vec3(0.64, 0.78, 1.1) + vec3(2.0, 0.0, 1.9);
  vec3 lights = vec3(0.787, 0.203, 0.536) + vec3(0.052, 0.058, 0.079) * sin(path);
  vec3 pulse = 0.803 + 0.176 * sin(3.86 * t + vec3(2.9, 0.0, 5.3) + 0.55 * cos(path));
  vec3 color = vec3(0.0);
  if (uv.y > 0.31) {
    vec3 tilt = 0.40 * cos(path);
    vec2 nearLight = vec2(lights.x, 0.409 + 0.016 * cos(0.87 * t));
    vec2 highLight = vec2(lights.y, 0.593 + 0.050 * sin(1.28 * t));
    vec2 farLight = vec2(lights.z, 0.458 + 0.036 * cos(1.41 * t));
    color = hills(uv, t);
    color = firefly(color, at(uv, highLight), 0.017, pulse.y, tilt.y);
    color = firefly(color, at(uv, farLight), 0.011, pulse.z, tilt.z);
    color = firefly(color, at(uv, nearLight), 0.022, pulse.x, tilt.x);
  }
  if (uv.y < 0.36) {
    color = inlet(color, uv, t * 0.68, lights, pulse * vec3(1.12, 0.55, 0.32));
  }
  illuminated(color, uv);
}
