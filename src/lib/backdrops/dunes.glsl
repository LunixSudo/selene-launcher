void main() {
  vec2 uv = gl_FragCoord.xy / u_resolution;
  float t = u_time * 0.06;
  vec2 sun = at(uv, vec2(0.73, 0.59));
  float r = length(sun);
  vec3 peach = vec3(1.0, 0.66, 0.42);
  vec3 sand = mix(vec3(0.92, 0.43, 0.28), vec3(1.0, 0.81, 0.56), u_light);
  vec3 ink = mix(vec3(0.08, 0.04, 0.14), vec3(0.60, 0.34, 0.42), u_light);
  vec3 zenith = mix(vec3(0.14, 0.09, 0.28), vec3(0.74, 0.76, 0.99), u_light);
  vec3 color = mix(sand, zenith, smoothstep(0.35, 0.92, uv.y));
  color += peach * 0.38 * glow(r, 0.25);
  color = mix(color, vec3(1.0, 0.88, 0.66), edge(r - 0.14));
  float wind = fbm(vec2(uv.x * 3.0 - t, uv.y * 22.0));
  color += vec3(0.14, 0.09, 0.09) * (wind - 0.5);
  for (int i = 0; i < 5; i++) {
    float layer = float(i);
    float x = uv.x * (4.8 + layer * 0.6) + 2.4 * layer + 0.14 * sin(t + layer);
    float crest = 0.45 - layer * 0.093 + (0.05 + layer * 0.015) * sin(x) + 0.025 * sin(1.8 * x + layer);
    float d = crest - uv.y;
    float slope = cos(x - d * 6.0) + 0.31 * cos(1.8 * x + layer);
    float shade = smoothstep(-0.32, 0.25, slope);
    float haze = glow(d, 0.052) * wind;
    vec3 dune = mix(sand, ink, clamp(0.12 + layer * 0.165 + 0.26 * shade + d * 0.7, 0.0, 1.0));
    dune += peach * (0.18 * haze + 0.19 * glow(d, 0.004)) * (1.0 - 0.75 * shade);
    color = mix(color, dune, edge(-d));
  }
  landscape(color, uv);
}
