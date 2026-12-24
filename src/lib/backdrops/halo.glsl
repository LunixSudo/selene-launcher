void main() {
  vec2 p = (gl_FragCoord.xy - 0.5 * u_resolution) / u_resolution.y;
  p.x -= 0.17;
  float t = u_time * 0.81 + 7.6;
  vec3 color = vec3(0.0);
  for (int i = 0; i < 3; i++) {
    float fi = float(i);
    vec2 q = p - 0.07 * vec2(sin(t * 0.21 + fi * 2.1), cos(t * 0.17 + fi * 1.7));
    float angle = atan(q.y, q.x + 0.00001);
    float wobble = 0.034 * sin(angle * 3.0 + t * 0.27 + fi * 2.0)
      + 0.014 * sin(angle * 5.0 - t * 0.21 + fi * 4.0)
      + 0.018 * sin(angle * 2.0 + fi + t * 0.4);
    float radius = 0.31 + 0.033 * fi + wobble;
    float d = abs(length(q) - radius);
    float width = max(0.0031, 0.88 / u_resolution.y);
    float core = 0.54 * exp(-d * d / (width * width)) + 0.52 * exp(-d * 53.0);
    float radiance = exp(-d * 6.3) * 0.37;
    float hue = t * 0.016 + fi * 0.1 + angle / 6.28318;
    vec3 tint = mix(spectrum(hue), u_accent, 0.46);
    float arc = sin(0.5 * (angle - t * 0.38 + fi * 2.1));
    float sweep = 0.36 / (1.0 + 29.0 * arc * arc);
    tint = mix(tint, vec3(0.97, 0.94, 1.0), sweep * (1.0 - u_light));
    color += tint * (core * (0.53 + sweep + 0.12 * u_light) + 0.56 * radiance);
  }
  finish(color);
}
