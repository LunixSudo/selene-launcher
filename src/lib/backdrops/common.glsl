// Older GPUs use half precision for mediump. That turns the noise into visible blocks.
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
uniform vec2 u_resolution;
uniform float u_time;
uniform vec3 u_accent;
uniform float u_light;
uniform vec4 u_background;
uniform mat3 u_hue;
uniform sampler2D u_noise;

float hash(vec2 p) {
  p = fract(p * vec2(123.34, 456.21));
  p += dot(p, p + 45.32);
  return fract(p.x * p.y);
}

// Integer coordinates sample one cell. Fractional coordinates blend the neighboring cells.
vec4 field(vec2 cell) {
  return texture2D(u_noise, (cell + 0.5) / 256.0);
}

float noise(vec2 p) {
  vec2 f = fract(p);
  vec2 u = f * f * (3.0 - 2.0 * f);
  return field(floor(p) + u).r;
}

vec3 spectrum(float t) {
  return 0.5 + 0.5 * cos(6.28318 * (t + vec3(0.0, 0.33, 0.67)));
}

// Light themes use softer versions of the same colors over the page. Premultiplied output lets the
// glow add up. On solid backgrounds, blend in the page color here so older GPUs get an opaque
// canvas to display.
void finish(vec3 color) {
  color = clamp(color, 0.0, 1.0) * mix(1.0, 0.7, u_light);
  float alpha = max(color.r, max(color.g, color.b));
  color += u_background.rgb * (1.0 - alpha) * u_background.a;
  alpha = mix(alpha, 1.0, u_background.a);
  // A little noise hides banding in soft gradients on 8-bit displays.
  float dither = (hash(gl_FragCoord.xy) - 0.5) / 255.0;
  gl_FragColor = clamp(vec4(min(u_hue * color, vec3(alpha)) + dither, alpha + dither), 0.0, 1.0);
}
