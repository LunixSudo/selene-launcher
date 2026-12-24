void main() {
  vec2 uv = gl_FragCoord.xy / u_resolution;
  float t = u_time * 0.14;
  vec2 moon = at(uv, vec2(0.70, 0.614 + 0.028 * sin(t * 0.51)));
  float r = length(moon);
  vec3 ink = mix(vec3(0.033, 0.049, 0.154), vec3(0.27, 0.46, 0.79), u_light);
  vec3 bay = mix(vec3(0.14, 0.43, 0.57), vec3(0.99, 0.83, 0.79), u_light);
  vec3 pearl = mix(vec3(0.87, 0.95, 1.0), vec3(1.0, 0.98, 0.84), u_light);
  vec3 color = mix(bay, ink, smoothstep(0.23, 0.87, uv.y));
  color += pearl * (0.13 * glow(r, 0.19) + 0.28 * line(r - 0.184, 0.001));
  color += starfield(moon, 11.0, 154.0) * 0.58;
  vec2 star = moon - vec2(0.075, 0.03 + 0.019 * cos(t));
  float shape = max(r - 0.136, 0.119 - length(moon - vec2(0.057, 0.054)));
  color = mix(color, pearl, max(edge(shape), sparkle(star, 0.022)));
  if (uv.y < 0.46) {
    vec3 foam = mix(vec3(0.38, 0.91, 0.91), vec3(0.84, 0.97, 1.0), u_light);
    vec3 deep = mix(vec3(0.025, 0.075, 0.18), vec3(0.14, 0.35, 0.62), u_light);
    for (int i = 0; i < 5; i++) {
      float layer = float(i);
      float x = uv.x * (7.4 + layer * 1.14) - t * (1.0 + layer * 0.3) + layer * 3.1;
      float crest = 0.38 - layer * 0.088 + 0.047 * sin(x) + 0.013 * sin(2.0 * x + 0.32 * t);
      float d = uv.y - crest;
      vec3 sea = mix(deep, foam, 0.49 - 0.103 * layer + 0.29 * d);
      if (u_light > 0.5) {
        float path = glow(moon.x + 0.03 * sin(x + layer), 0.11 + 0.015 * layer);
        sea += vec3(0.20, 0.12, 0.05) * path * glow(d, 0.049);
      }
      color = mix(color, sea, edge(d));
      color += foam * line(d, 0.0018) * (0.31 + 0.22 * cos(x + t * 2.0));
    }
  }
  landscape(color, uv);
}
