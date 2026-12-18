vec3 fold(vec3 sky, vec2 p, vec3 shade, vec3 lit) {
  float shoulder = p.y + max(p.x * 0.68, -p.x * 0.97);
  vec3 face = mix(shade, lit, edge(p.x - 0.36 * p.y));
  return mix(sky, face, edge(shoulder));
}

void main() {
  vec2 uv = gl_FragCoord.xy / u_resolution;
  float t = u_time * 0.093;
  vec2 sun = at(uv, vec2(0.34 + 0.036 * cos(t), 0.58 + 0.045 * sin(t)));
  float r = length(sun);
  vec3 ink = mix(vec3(0.058, 0.078, 0.22), vec3(0.44, 0.58, 0.84), u_light);
  vec3 lilac = mix(vec3(0.51, 0.38, 0.73), vec3(0.97, 0.83, 0.92), u_light);
  vec3 peach = mix(vec3(1.0, 0.63, 0.52), vec3(1.0, 0.91, 0.75), u_light);
  vec3 color = mix(lilac, ink, smoothstep(0.29, 0.93, uv.y));
  color = mix(color, peach, 0.66 * glow(r, 0.33));
  color += vec3(0.92, 0.73, 0.63) * line(r - 0.182, 0.00094) * 0.45;
  color = mix(color, vec3(1.0, 0.94, 0.83), edge(r - 0.136));
  float height = uv.y + 0.13 * uv.x;
  float drift = 0.5 + 0.4 * cos(uv.x * 7.0 - t);
  color += vec3(0.93, 0.77, 0.71) * (line(height - 0.76, 0.008) * drift
    + line(height - 0.79, 0.0017) * (1.0 - drift)) * 0.25;
  color += 0.42 * starfield(at(uv, vec2(0.5)), 10.0, 23.0);
  if (uv.y < 0.68) {
    vec2 p = vec2(uv.x * 1.6, uv.y);
    color = fold(color, p - vec2(0.06, 0.515), lilac * 0.78, lilac);
    color = fold(color, p - vec2(0.83, 0.505), lilac * 0.76, mix(lilac, peach, 0.51));
    color = fold(color, p - vec2(1.20, 0.66), ink * 1.33, mix(ink, lilac, 0.68));
    color = fold(color, p - vec2(0.32, 0.394), ink, mix(ink, lilac, 0.48));
    color = fold(color, p - vec2(1.54, 0.50), ink * 0.85, mix(ink, lilac, 0.22));
    float low = 0.059 + 0.42 * abs(uv.x - 0.51);
    color = mix(color, ink * 0.76, edge(uv.y - low));
  }
  landscape(color, uv);
}
