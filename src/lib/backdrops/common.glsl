// Old GPUs run mediump at half precision, which breaks the noise into blocks.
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

// Integer coordinates sample a single cell. Fractional coordinates blend its neighbours.
vec4 field(vec2 cell) {
  return texture2D(u_noise, (cell + 0.5) / 256.0);
}

float noise(vec2 p) {
  vec2 f = fract(p);
  vec2 u = f * f * (3.0 - 2.0 * f);
  return field(floor(p) + u).r;
}

float fbm(vec2 p) {
  float value = 0.0;
  float amplitude = 0.5;
  for (int i = 0; i < 4; i++) {
    value += amplitude * noise(p);
    p *= 2.03;
    amplitude *= 0.5;
  }
  return value;
}

vec3 spectrum(float t) {
  return 0.5 + 0.5 * cos(6.28318 * (t + vec3(0.0, 0.33, 0.67)));
}

// Light themes get the same colours, a little softer, laid over the page instead of glowing.
// The output is premultiplied, so light adds up the way a glow does. Over a solid page the
// page colour is blended in here: an opaque canvas leaves old GPUs nothing to composite wrong.
void finish(vec3 color) {
  color = clamp(color, 0.0, 1.0) * mix(1.0, 0.7, u_light);
  float alpha = max(color.r, max(color.g, color.b));
  color += u_background.rgb * (1.0 - alpha) * u_background.a;
  alpha = mix(alpha, 1.0, u_background.a);
  // A touch of noise hides the steps an 8-bit screen makes of soft gradients.
  float dither = (hash(gl_FragCoord.xy) - 0.5) / 255.0;
  gl_FragColor = clamp(vec4(min(u_hue * color, vec3(alpha)) + dither, alpha + dither), 0.0, 1.0);
}
