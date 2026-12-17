void main() {
  vec2 uv = gl_FragCoord.xy / u_resolution;
  vec2 p = at(uv, vec2(0.66, 0.38));
  float t = u_time * 0.09;
  vec3 pearl = mix(vec3(0.69, 0.84, 1.0), vec3(1.0, 0.93, 0.82), u_light);
  vec3 land = mix(vec3(0.078, 0.105, 0.235), vec3(0.45, 0.51, 0.77), u_light);
  if (p.y < 0.0) {
    float depth = -p.y / 0.38;
    float rows = 90.0 * log(1.0 + depth);
    float ripple = noise(vec2(p.x * 17.0 + t, rows - t * 2.6));
    ripple += 0.52 * noise(vec2(p.x * 39.0 - t, rows * 1.64 + t * 1.8)) - 0.76;
    float lane = glow(p.x + ripple * (0.12 + depth * 0.21), 0.034 + depth * 0.12);
    float reflection = 0.29 + 0.86 * smoothstep(0.03, 0.29, ripple);
    vec3 sea = mix(land * 1.33, land * 0.38, depth * (1.0 - u_light * 0.57));
    sea += pearl * (0.09 + 0.17 * ripple) * (1.0 - depth * 0.6);
    sea += pearl * lane * reflection * (1.0 - depth * 0.64);
    landscape(sea, uv);
    return;
  }
  float r = length(p - vec2(0.0, 0.235));
  vec3 night = mix(vec3(0.29, 0.25, 0.49), vec3(0.036, 0.049, 0.165), smoothstep(0.0, 0.54, p.y));
  vec3 day = mix(vec3(1.0, 0.82, 0.76), vec3(0.51, 0.65, 0.96), smoothstep(0.0, 0.54, p.y));
  vec3 sky = mix(night, day, u_light);
  sky += 0.42 * starfield(p, 18.0, 142.0) * (1.0 - u_light);
  sky += pearl * glow(r, 0.18) * (0.43 - 0.27 * u_light);
  sky = mix(sky, vec3(1.0, 0.98, 0.90), edge(r - 0.092));
  float clouds = fbm(p * vec2(2.7, 23.0) + vec2(t, 0.0));
  float haze = smoothstep(0.46, 0.79, clouds) * glow(p.y - 0.12, 0.16);
  sky = mix(sky, mix(vec3(0.54, 0.47, 0.75), vec3(1.0, 0.88, 0.83), u_light), haze * 0.75);
  float coast = ridge(p.x * 0.8, 1.7) * 0.7 + 0.20 * abs(p.x) - 0.12;
  sky = mix(sky, land, edge(p.y - coast));
  landscape(sky, uv);
}
