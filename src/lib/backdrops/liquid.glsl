void main() {
  float aspect = u_resolution.x / u_resolution.y;
  vec2 uv = gl_FragCoord.xy / u_resolution.y;
  float t = u_time * 0.12;
  vec3 colors[4];
  colors[0] = u_accent;
  colors[1] = mix(vec3(1.0, 0.3, 0.65), spectrum(t * 0.1 + 0.9), 0.3);
  colors[2] = vec3(0.1, 0.8, 0.95);
  colors[3] = mix(vec3(1.0, 0.6, 0.25), spectrum(t * 0.1 + 0.3), 0.3);
  vec2 warped = uv + 0.15 * vec2(sin(uv.y * 4.0 + t), cos(uv.x * 3.0 - t));
  warped += 0.045 * sin(warped.yx * 9.0 + t * 1.6);
  vec3 color = vec3(0.0);
  float total = 0.0;
  for (int i = 0; i < 4; i++) {
    float fi = float(i);
    vec2 center = vec2(
      (0.5 + 0.42 * sin(t * (0.7 + fi * 0.13) + fi * 1.9)) * aspect,
      0.5 + 0.42 * cos(t * (0.6 + fi * 0.17) + fi * 2.7)
    );
    float weight = 1.0 / (0.002 + pow(length(warped - center), 4.0));
    color += colors[i] * weight;
    total += weight;
  }
  float rim = abs(warped.y - 0.46 + 0.14 * sin(4.0 * warped.x + t));
  color = color / total * (0.32 + 0.24 * exp(-rim * 8.0));
  color += vec3(0.45, 0.66, 0.9) * (0.085 * exp(-rim * 14.0) + 0.075 * exp(-rim * 120.0));
  finish(color);
}
