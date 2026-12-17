void main() {
  vec2 uv = gl_FragCoord.xy / u_resolution;
  float t = u_time * 0.25;
  vec3 color = vec3(0.0);
  for (int i = 0; i < 7; i++) {
    float fi = float(i);
    float y = 0.34 + fi * 0.048
      + 0.128 * sin(uv.x * (2.2 + fi * 0.35) + t * (1.0 + fi * 0.2) + fi * 0.72)
      + 0.05 * sin(uv.x * 5.1 - t * 0.7 + fi * 0.92);
    float d = abs(uv.y - y);
    float line = 0.60 * exp(-d * d / 0.000007) + 0.22 * exp(-d * 14.0);
    vec3 tint = mix(u_accent, spectrum(fi * 0.047 + uv.x * 0.33 + t * 0.038), 0.66);
    color += tint * line * (0.65 + 0.35 * cos(uv.x * 5.0 + fi + t));
  }
  finish(color);
}
