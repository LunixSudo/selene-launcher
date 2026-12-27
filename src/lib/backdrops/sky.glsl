// Use screen coordinates for a fixed horizon. Measure distances in window heights.
vec2 at(vec2 uv, vec2 center) {
  return (uv - center) * vec2(u_resolution.x / u_resolution.y, 1.0);
}

float edge(float d) {
  float pixel = 0.8 / u_resolution.y;
  return 1.0 - smoothstep(-pixel, pixel, d);
}

float glow(float distance, float width) {
  float r = distance / width;
  return 1.0 / (1.0 + r * r);
}

// Try one star per cell. Give faint stars a soft center and save the cross for the brightest ones.
float starfield(vec2 p, float density, float seed) {
  vec2 grid = p * density;
  vec4 cell = field(floor(grid) + seed);
  float id = cell.r;
  vec2 delta = fract(grid) - 0.5 - (cell.gb - 0.5) * 0.78;
  float width = density * max(0.00138, 1.0 / u_resolution.y) * (0.82 + 0.62 * id * id);
  vec2 d = abs(delta) / width;
  float r = dot(d, d);
  float flicker = 0.83 + 0.17 * sin(u_time * (0.65 + id) + cell.a * 20.0);
  float bright = smoothstep(0.94, 1.0, id);
  float shine = exp(-r * 2.25) + bright * (0.20 / (0.6 + r)
    + 0.17 * exp(-min(d.x, d.y) * 6.0 - max(d.x, d.y) * 0.6));
  return shine * flicker * smoothstep(0.45, 0.99, id);
}

float sparkle(vec2 p, float size) {
  vec2 d = abs(p) * vec2(1.3, 1.0);
  return edge(d.x + d.y + 4.0 * d.x * d.y / size - size);
}

float line(float d, float width) {
  return edge(abs(d) - max(width, 0.52 / u_resolution.y));
}

void landscape(vec3 color, vec2 uv, float topShade) {
  // Keep bright parts of the sky away from the title bar and the page heading.
  vec3 shade = mix(vec3(0.028, 0.038, 0.105), vec3(0.93, 0.94, 0.99), u_light);
  float top = smoothstep(0.70, 1.0, uv.y);
  float vignette = 0.14 * dot(uv - 0.5, uv - 0.5);
  color = mix(color, shade, topShade * top + vignette);
  float alpha = mix(0.93, 1.0, u_background.a);
  float grain = (hash(gl_FragCoord.xy) - 0.5) / 255.0;
  color = u_hue * clamp(color, 0.0, 1.0);
  gl_FragColor = vec4(clamp(color + grain, 0.0, 1.0) * alpha, alpha);
}


void landscape(vec3 color, vec2 uv) {
  landscape(color, uv, 0.62);
}

void illuminated(vec3 color, vec2 uv) {
  landscape(clamp(color, 0.0, 1.0), uv, 0.71);
}
