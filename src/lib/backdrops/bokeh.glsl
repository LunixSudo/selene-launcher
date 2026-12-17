// Each moving layer has its own field of lights, with room for a soft rim inside each cell.
vec3 lens(vec2 uv, float scale, float speed, float layer) {
  vec2 grid = uv * scale + vec2(0.13 * sin(u_time * 0.15 + layer), layer - speed * u_time);
  vec4 light = field(floor(grid));
  float radius = 0.063 + light.b * 0.25;
  vec2 center = 0.5 + (light.rg - 0.5) * (0.98 - 2.2 * radius);
  float d = length(fract(grid) - center) / radius;
  float disc = 1.0 - smoothstep(0.6 + light.g * 0.26, 1.07, d);
  float rim = 1.0 - smoothstep(0.0, 0.16, abs(d - 0.89));
  float pulse = 0.8 + 0.2 * sin(u_time * (0.32 + light.a * 0.4) + light.g * 6.28);
  vec3 tint = mix(vec3(1.0, 0.58, 0.16), u_accent, smoothstep(0.2, 0.74, light.a));
  return tint * pulse * (disc * 0.65 + rim * 0.25) * smoothstep(0.49, 0.74, light.r);
}

void main() {
  vec2 uv = gl_FragCoord.xy / u_resolution.y;
  vec3 honey = vec3(1.0, 0.53, 0.18);
  float x = gl_FragCoord.x / u_resolution.x;
  vec3 color = mix(u_accent, honey, x) * (0.04 + 0.27 * exp(-abs(uv.y - 0.44) * 4.0));
  color += 0.50 * lens(uv, 2.2, 0.043, 13.0);
  color += 0.39 * lens(mat2(0.96, 0.28, -0.28, 0.96) * uv, 3.6, 0.068, 52.0);
  color += 0.36 * lens(mat2(0.96, -0.28, 0.28, 0.96) * uv, 5.2, 0.052, 79.0);
  finish(color);
}
