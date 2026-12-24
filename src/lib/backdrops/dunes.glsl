void main() {
  vec2 uv = gl_FragCoord.xy / u_resolution;
  float t = u_time * 0.098;
  vec2 sun = at(uv, vec2(0.69, 0.563 + 0.021 * cos(t * 0.64)));
  float r = length(sun);
  vec3 sand = mix(vec3(0.97, 0.53, 0.32), vec3(1.0, 0.82, 0.62), u_light);
  vec3 ink = mix(vec3(0.088, 0.049, 0.178), vec3(0.57, 0.34, 0.53), u_light);
  vec3 zenith = mix(ink, vec3(0.70, 0.74, 0.97), u_light);
  vec3 color = mix(sand, zenith, smoothstep(0.34, 0.91, uv.y));
  color += vec3(1.0, 0.51, 0.28) * glow(r, 0.21) * (0.32 - 0.20 * u_light);
  color += 0.37 * starfield(sun, 8.0, 91.0);
  vec3 gold = mix(vec3(1.0, 0.71, 0.37), vec3(1.0, 0.97, 0.80), smoothstep(-0.15, 0.08, sun.y));
  float heat = sin(57.0 * sun.x + 5.2 * t + sin(121.0 * sun.y - t * 3.2));
  float horizon = sun.y + 0.0018 * heat * smoothstep(0.028, 0.158, -sun.y);
  float stripe = abs(fract(horizon * 39.0) - 0.5) / 39.0;
  float cut = edge(stripe + horizon * 0.054);
  color = mix(color, gold, edge(r - 0.171) * (1.0 - cut));
  if (uv.y < 0.52) {
    for (int i = 0; i < 5; i++) {
      float layer = float(i);
      float x = uv.x * (5.2 + layer * 0.83) + layer * 2.71
        + 0.42 * sin(3.92 + layer) + 0.11 * sin(t + layer);
      float dune = 0.414 - layer * 0.089 + 0.084 * sin(x);
      float d = uv.y - dune;
      float shade = 0.16 + 0.17 * layer - 0.31 * d - 0.087 * cos(x);
      vec3 hill = mix(sand, ink, min(1.0, shade));
      float wind = x - t * 1.38;
      float ripple = d + 0.038 + 0.026 * cos(x + t * 0.58);
      hill += sand * line(ripple, 0.001) * (0.13 + 0.11 * sin(x + t));
      float crest = 0.55 + 0.45 * sin(wind * 2.1);
      if (abs(d) < 0.088) {
        float grains = field(vec2(wind * 8.0, 64.0 * d + layer)).r;
        float dust = 0.026 * crest * (0.4 + grains);
        color += gold * glow(d, 0.002 + dust) * (0.04 + 0.10 * grains) * crest;
      }
      color = mix(color, hill, edge(d));
      color += gold * line(d, 0.00092) * (0.035 + 0.21 * crest);
    }
  }
  landscape(color, uv);
}
