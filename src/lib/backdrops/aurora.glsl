// Three triangles in each cell keep the firs legible even in the gallery.
float forest(vec2 p, float ground, float spacing, float seed) {
  float base = p.y - ground;
  if (base > 3.2 * spacing) return 0.0;
  float cell = p.x / spacing + seed;
  vec4 tree = field(vec2(floor(cell), seed));
  float h = spacing * (0.54 + 2.54 * tree.r * tree.r);
  float x = abs(fract(cell) - 0.5 + 0.21 * (tree.g - 0.5)) * spacing;
  float trunk = max(x - 0.034 * spacing, base - 0.25 * h);
  float low = max(x - (0.64 * h - base) * 0.31, 0.16 * h - base);
  float mid = max(x - (0.81 * h - base) * 0.27, 0.37 * h - base);
  float tip = max(x - (h - base) * 0.23, 0.55 * h - base);
  return edge(min(base, min(min(low, mid), min(tip, trunk))));
}

float ribbon(vec2 uv, float t, float offset, float slope) {
  float x = uv.x + uv.y * 0.17;
  float phase = x * 7.0 + t;
  float hem = offset + slope * (x - 0.5) + 0.105 * sin(phase)
    + 0.036 * sin(x * 13.0 - 0.68 * t);
  float d = uv.y - hem;
  float height = 0.21 + 0.08 * cos(phase + 0.6);
  float rays = 0.68 + 0.32 * field(vec2(x * 94.0 + 1.6 * t, 3.0 + t)).r;
  float wash = smoothstep(-0.022, 0.012, d) * glow(d, height * 0.58) * rays;
  return 0.58 * wash + 0.19 * glow(d, 0.014)
    + 0.27 * line(d, 0.0014) + 0.13 * glow(d, height);
}

void main() {
  vec2 uv = gl_FragCoord.xy / u_resolution;
  vec2 p = at(uv, vec2(0.5, 0.0));
  float t = u_time * 0.12;
  vec3 horizon = mix(vec3(0.16, 0.38, 0.47), vec3(0.98, 0.86, 0.98), u_light);
  vec3 zenith = mix(vec3(0.031, 0.045, 0.15), vec3(0.43, 0.66, 0.89), u_light);
  vec3 color = mix(horizon, zenith, smoothstep(0.05, 0.68, uv.y));
  float phase = uv.x * 4.1 + t * 0.58;
  vec3 mint = mix(vec3(0.23, 0.95, 0.75), vec3(0.36, 0.57, 1.0), 0.5 + 0.47 * cos(phase));
  vec3 lilac = vec3(0.54, 0.36, 1.0);
  vec3 lights = mint * ribbon(uv, t, 0.57, -0.31)
    + 0.62 * lilac * ribbon(uv, 1.4 - 0.71 * t, 0.42, 0.18);
  color += mix(lights, (lights - lights.bgr * 0.32) * 0.54, u_light);
  color += 0.56 * starfield(p, 14.0, 176.0);
  if (uv.y < 0.44) {
    float valley = abs(uv.x - 0.47);
    float far = 0.095 + 0.19 * valley + 0.035 * sin(uv.x * 12.0 + 1.3);
    float near = 0.03 + 0.22 * valley + 0.024 * sin(uv.x * 15.0 - 0.8);
    vec3 grove = mix(vec3(0.066, 0.15, 0.26), vec3(0.52, 0.72, 0.85), u_light);
    vec3 pine = mix(vec3(0.024, 0.052, 0.123), vec3(0.32, 0.52, 0.69), u_light);
    color = mix(color, grove, forest(p, far, 0.036, 17.0));
    color = mix(color, pine, forest(p, near, 0.078, 9.0));
  }
  landscape(color, uv);
}
