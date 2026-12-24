float vapor(vec2 uv, float t, float height, float scale) {
  float x = uv.x * 7.3 - t;
  float cap = 0.53 + 0.31 * sin(x) + 0.16 * sin(2.0 * x + 1.4);
  float d = uv.y + 0.13 * uv.x - height - 0.008 * cos(x * 1.5);
  float w = scale * cap * cap;
  return cap * (edge(abs(d) - w) + 0.44 * glow(d, w + 0.008));
}

float swallow(vec2 p, float t) {
  float x = abs(p.x);
  float y = x * (0.25 + 0.26 * cos(t)) - 0.0016 * sin(x * 185.0);
  return edge(max(abs(p.y - y) - 0.0021 + 0.115 * x, x - 0.016));
}

vec3 fold(vec3 sky, vec2 p, vec3 shade, vec3 lit) {
  float shoulder = p.y + max(p.x * 0.68, -p.x * 0.97);
  vec3 face = mix(shade, lit, edge(p.x - 0.36 * p.y));
  float rim = glow(shoulder, 0.023);
  face += (0.044 * rim - 0.16 * shoulder) * lit;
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
  float clouds = vapor(uv, t, 0.779, 0.009) + 0.43 * vapor(uv, t * 1.27, 0.801, 0.003)
    + 0.69 * vapor(uv, t * 0.68, 0.573, 0.005);
  color = mix(color, vec3(1.0, 0.91, 0.86), 0.34 * clouds);
  color += 0.42 * starfield(at(uv, vec2(0.5)), 10.0, 23.0) * smoothstep(0.136, 0.22, r);
  float fly = fract(t * 0.29);
  vec2 birds = at(uv, vec2(1.17 - 1.36 * fly, 0.58 + 0.09 * sin(t * 2.0)));
  if (abs(birds.x) < 0.13 && abs(birds.y) < 0.065) {
    float flap = 2.7 * u_time;
    float flock = swallow(birds * 0.84, flap)
      + swallow((birds - vec2(0.058, 0.034)) * 1.16, flap + 1.2)
      + swallow((birds - vec2(0.097, -0.015)) * 1.06, flap - 2.3);
    color = mix(color, ink * 0.64, 0.83 * flock);
  }
  if (uv.y < 0.68) {
    vec2 p = vec2(uv.x * 1.6, uv.y);
    color = fold(color, p - vec2(0.06, 0.515), lilac * 0.78, lilac);
    color = fold(color, p - vec2(0.83, 0.505), lilac * 0.76, mix(lilac, peach, 0.51));
    color = fold(color, p - vec2(1.20, 0.66), ink * 1.33, mix(ink, lilac, 0.68));
    float haze = glow(uv.y - 0.30 - 0.025 * sin(t + p.x * 7.0), 0.074);
    color = mix(color, peach, 0.16 * haze);
    color = fold(color, p - vec2(0.32, 0.394), ink, mix(ink, lilac, 0.48));
    color = fold(color, p - vec2(1.54, 0.50), ink * 0.85, mix(ink, lilac, 0.22));
    float low = 0.059 + 0.42 * abs(uv.x - 0.51);
    color = mix(color, ink * 0.76, edge(uv.y - low));
  }
  landscape(color, uv);
}
