void main() {
  vec2 uv = gl_FragCoord.xy / u_resolution;
  float t = u_time * 0.114 + 5.44;
  float pixel = 1.0 / u_resolution.y;
  vec3 color = vec3(0.0);
  for (int i = 0; i < 7; i++) {
    float layer = float(i);
    float phase = t * (0.78 + 0.112 * layer) + 2.2 + layer * 1.60;
    float angle = uv.x * (2.2 + layer * 0.35) + phase;
    float crest = 0.34 + layer * 0.048 + 0.128 * sin(angle)
      + 0.05 * sin(uv.x * 5.1 - t * 0.7 + layer * 0.92);
    float d = uv.y - crest;
    float width = max(pixel * 0.72, 0.0017);
    float core = glow(d, width) * (0.59 + 0.17 * u_light);
    float wash = 0.104 * glow(d, 0.073) + 0.082 * glow(d - 0.018, 0.031);
    float flare = glow(sin(angle * 0.72 - t * 0.84), 0.26);
    vec3 tint = mix(u_accent, spectrum(layer * 0.047 + uv.x * 0.33 + t * 0.038), 0.63);
    tint = mix(tint, vec3(0.91, 0.96, 1.0), 0.58 * flare * (1.0 - u_light));
    color += tint * (core + wash) * (0.74 + 0.24 * cos(uv.x * 5.0 + layer + t) + 0.15 * flare);
  }
  finish(color);
}
