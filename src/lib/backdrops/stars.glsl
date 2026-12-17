float meteor(vec2 uv) {
  float phase = u_time / 9.0;
  float age = fract(phase) * 7.0;
  if (age >= 1.0) return 0.0;
  vec2 start = vec2(0.32, 0.86) + vec2(0.64, -0.25) * hash(vec2(floor(phase), 3.8));
  vec2 p = at(uv, start);
  float along = dot(p, vec2(-0.8, -0.6)) - 0.52 * age;
  float across = dot(p, vec2(0.6, -0.8));
  return glow(across, 0.0014) * exp(min(along, 0.0) * 26.0) * edge(along) * sin(age * 3.14159);
}

float glint(vec2 p, vec2 center, float size) {
  vec2 d = abs(p - center) / size;
  float core = glow(length(d), 0.003);
  float streak = glow(d.x, 0.0008) * glow(d.y, 0.012) + glow(d.x, 0.009) * glow(d.y, 0.0008);
  return (core + streak * 0.55 + glow(length(d), 0.019) * 0.18)
    * (0.82 + 0.18 * cos(1.4 * u_time + center.x * 23.0));
}

void main() {
  vec2 uv = gl_FragCoord.xy / u_resolution;
  vec2 p = at(uv, vec2(0.5));
  vec2 drift = vec2(sin(u_time * 0.046), cos(u_time * 0.032)) * 0.035;
  vec2 q = p + drift;
  vec2 axis = mat2(0.8, -0.6, 0.6, 0.8) * q;
  float cloud = fbm(axis * vec2(3.0, 8.0) + 3.0);
  float strand = fbm(axis * 15.0 + cloud * 1.45);
  float band = glow(axis.y - 0.13 * (cloud - 0.5), 0.17);
  float dust = band * (0.3 + cloud) * (0.25 + 0.9 * strand);
  float lane = smoothstep(0.44, 0.76, strand + (cloud - 0.5) * 0.26);
  dust *= 0.64 + 0.82 * lane;
  vec3 ink = mix(vec3(0.12, 0.41, 0.67), vec3(0.66, 0.27, 0.65),
    smoothstep(-0.4, 0.4, axis.x + 0.4 * (strand - 0.5)));
  vec3 night = vec3(0.019, 0.026, 0.085) + ink * dust * 0.82;
  night += vec3(0.08, 0.10, 0.24) * cloud;
  vec3 day = vec3(0.83, 0.87, 0.98) - (1.0 - ink) * (0.08 + 0.4 * dust);
  float stars = 0.69 * starfield(q, 45.0, 43.0) + 1.8 * starfield(p + drift * 1.75, 12.0, 98.0);
  stars += starfield(p + drift * 0.7, 85.0, 167.0) * dust * 0.84 + meteor(uv);
  vec2 nearStars = p + drift * 1.4;
  stars += glint(nearStars, vec2(-0.46, 0.18), 1.0) + glint(nearStars, vec2(0.36, 0.135), 1.18)
    + glint(nearStars, vec2(-0.23, -0.29), 0.59) + glint(nearStars, vec2(0.63, -0.16), 0.74);
  vec3 color = mix(night, day, u_light);
  landscape(color + stars * vec3(0.91, 0.93, 1.0), uv);
}
