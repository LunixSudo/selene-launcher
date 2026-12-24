float meteor(vec2 uv) {
  const vec2 direction = vec2(-0.8, -0.6);
  const float trailLength = 0.25;
  float travel = mod(u_time, 9.0) * 0.52;
  // Even on an ultrawide display the whole trail has crossed the bottom by then.
  if ((travel - trailLength) * -direction.y > 1.0) return 0.0;
  float entry = mix(0.43, 0.99, hash(vec2(floor(u_time / 9.0), 3.8)));
  vec2 p = at(uv, vec2(entry, 1.0));
  float behind = travel - dot(p, direction);
  float across = dot(p, vec2(0.6, -0.8));
  float tail = clamp(1.0 - behind / trailLength, 0.0, 1.0);
  float width = max(0.0014, 0.9 / u_resolution.y);
  return glow(across, width) * edge(-behind) * tail * tail * tail;
}

float glint(vec2 p, vec2 center, float size) {
  vec2 d = abs(p - center) / size;
  return (sparkle(d, 0.019) + glow(length(d), 0.021) * 0.24)
    * (0.82 + 0.18 * cos(1.4 * u_time + center.x * 23.0));
}

void main() {
  vec2 uv = gl_FragCoord.xy / u_resolution;
  vec2 p = at(uv, vec2(0.5));
  vec2 drift = vec2(sin(u_time * 0.046), cos(u_time * 0.032)) * 0.035;
  vec2 q = p + drift;
  vec2 axis = mat2(0.8, -0.6, 0.6, 0.8) * q;
  vec3 ink = mix(vec3(0.14, 0.29, 0.71), vec3(0.66, 0.27, 0.73),
    smoothstep(-0.52, 0.57, axis.x));
  float band = glow(axis.y + 0.065 * sin(axis.x * 5.1 + u_time * 0.08), 0.18);
  float ring = length(axis * vec2(0.32, 1.0));
  float orbit = line(ring - 0.164, 0.0009) + line(ring - 0.208, 0.00065);
  float angle = u_time * 0.094;
  vec2 spark = axis - 0.208 * vec2(cos(angle) / 0.32, sin(angle));
  vec3 night = vec3(0.027, 0.032, 0.104) + ink * (0.07 + 0.49 * band);
  vec3 day = vec3(0.89, 0.92, 0.99) - (1.0 - ink) * (0.06 + 0.32 * band);
  float stars = 0.77 * starfield(q, 28.0, 43.0) + 1.42 * starfield(p + drift * 1.75, 11.0, 98.0);
  stars += edge(length(spark) - 0.009) + 0.31 * glow(length(spark), 0.019);
  stars += meteor(uv) * (1.0 + u_light);
  vec2 nearStars = p + drift * 1.4;
  stars += glint(nearStars, vec2(-0.46, 0.18), 1.0) + glint(nearStars, vec2(0.36, 0.135), 1.18)
    + glint(nearStars, vec2(-0.23, -0.29), 0.59) + glint(nearStars, vec2(0.63, -0.16), 0.74);
  vec3 color = mix(night, day, u_light);
  color += mix(vec3(0.182, 0.186, 0.20), vec3(-0.15, -0.12, -0.04), u_light) * orbit;
  landscape(color + stars * vec3(0.91, 0.93, 1.0), uv);
}
