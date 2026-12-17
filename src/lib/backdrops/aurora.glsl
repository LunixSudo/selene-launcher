vec3 curtain(vec2 uv, float t, float height, float bend) {
  float x = uv.x + (uv.y - 0.5) * (0.28 * uv.x - 0.2);
  float fold = sin(6.6 * x + t) + 0.46 * sin(13.0 * x - 0.67 * t);
  float wave = x + 0.055 * fold;
  float hem = height + bend * (x - 0.5) + 0.073 * fold
    + 0.034 * sin(20.0 * wave - t) + 0.011 * sin(43.0 * wave + t) + 0.006 * sin(81.0 * wave + t);
  float d = uv.y - hem;
  float threads = noise(vec2(wave * 88.0 - t * 1.9, t * 0.24));
  float bands = noise(vec2(wave * 15.0 + t, t * 0.7));
  float filament = noise(vec2(wave * 290.0 + 1.3 * threads, t * 0.52));
  float peak = 0.15 + 0.32 * bands + 0.42 * threads + 0.23 * filament;
  float veil = exp(-max(0.0, d) * (5.2 - 2.4 * bands)) * smoothstep(-0.023, 0.018, d);
  float foot = 0.28 * glow(d, 0.012) + 0.33 * glow(d, 0.003);
  vec3 green = mix(vec3(0.08, 0.75, 0.92), vec3(0.05, 1.0, 0.51), 0.68 + 0.32 * sin(wave * 9.0 + t));
  vec3 violet = vec3(0.52, 0.26, 0.98);
  vec3 color = mix(green, violet, smoothstep(0.045, 0.29, d));
  color += vec3(0.36, 0.10, 0.19) * glow(d, 0.008);
  return color * (foot + veil) * peak * (0.46 + 0.54 * bands);
}

void main() {
  vec2 uv = gl_FragCoord.xy / u_resolution;
  float t = u_time * 0.16;
  vec2 p = at(uv, vec2(0.5, 0.0));
  vec3 sky = mix(vec3(0.13, 0.28, 0.40), vec3(0.012, 0.028, 0.105), smoothstep(0.05, 0.60, uv.y));
  sky += vec3(0.08, 0.09, 0.25) * glow(uv.x - 0.75, 0.34);
  vec3 lights = curtain(uv, t, 0.43, 0.39) + 0.52 * curtain(uv, 1.6 - t * 0.68, 0.57, -0.25);
  sky += 0.83 * lights + starfield(p, 26.0, 176.0) * 0.62;
  vec3 day = mix(vec3(0.94, 0.90, 0.97), vec3(0.43, 0.62, 0.88), uv.y);
  day += (lights - lights.bgr * 0.32) * 0.45;
  vec3 color = mix(sky, day, u_light);

  float valley = abs(uv.x - 0.52);
  float farLine = 0.04 + 0.25 * valley + ridge(p.x, 3.2);
  float nearLine = 0.01 + 0.18 * valley + 0.76 * ridge(p.x, 8.6);
  float snow = glow(uv.y - farLine, 0.002) * smoothstep(0.16, 0.31, farLine);
  vec3 farRock = mix(vec3(0.065, 0.135, 0.23), vec3(0.62, 0.72, 0.87), u_light);
  farRock += vec3(0.035, 0.07, 0.09) * smoothstep(0.0, 0.065, farLine - uv.y);
  farRock += snow * vec3(0.14, 0.19, 0.22);
  color = mix(color, farRock, edge(uv.y - farLine));
  vec3 nearRock = mix(vec3(0.019, 0.045, 0.10), vec3(0.43, 0.56, 0.75), u_light);
  color = mix(color, nearRock, edge(uv.y - nearLine));
  landscape(color, uv);
}
