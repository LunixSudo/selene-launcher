void main() {
  vec2 uv = gl_FragCoord.xy / u_resolution;
  float aspect = u_resolution.x / u_resolution.y;
  vec2 d = uv - vec2(0.08, 1.12);
  d.x *= aspect;
  float t = u_time;
  float angle = atan(d.x, -d.y);
  float dist = length(d);

  float beams = pow(fbm(vec2(angle * 6.0, t * 0.07)), 3.0) * 2.4
    + pow(noise(vec2(angle * 22.0 + 3.0, t * 0.2)), 6.0) * 1.4;
  float cone = smoothstep(-0.2, 0.25, angle) * (1.0 - smoothstep(0.95, 1.6, angle));
  float fall = exp(-dist * 0.85);
  float light = beams * cone * fall;

  // Dust drifting through the light: round specks that fade in and out.
  vec2 g = uv * vec2(aspect, 1.0) * 26.0 + vec2(t * 0.25, -t * 0.45);
  vec2 cell = floor(g);
  vec2 jitter = vec2(hash(cell), hash(cell + 3.1)) - 0.5;
  float speck = 1.0 - smoothstep(0.0, 0.16, length(fract(g) - 0.5 - jitter * 0.6));
  float twinkle = 0.5 + 0.5 * sin(t * 1.4 + hash(cell + 5.0) * 40.0);
  float dust = step(0.9, hash(cell + 11.0)) * speck * twinkle;

  vec3 prism = mix(vec3(0.29, 0.61, 1.0), vec3(1.0, 0.65, 0.34), 0.5 + 0.5 * sin(angle * 5.0 + t * 0.12));
  vec3 tint = mix(vec3(1.0, 0.95, 0.88), mix(prism, u_accent, 0.28), 0.89);
  vec3 color = tint * light * 0.92
    + vec3(1.0, 0.97, 0.9) * dust * cone * fall * 0.9
    + u_accent * exp(-dist * 1.6) * 0.43;
  finish(color * (1.0 - 0.5 * smoothstep(0.74, 1.0, uv.y)));
}
