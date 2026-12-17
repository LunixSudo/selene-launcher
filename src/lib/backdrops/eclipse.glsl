void main() {
  vec2 uv = gl_FragCoord.xy / u_resolution;
  float t = u_time * 0.095;
  vec2 p = at(uv, vec2(0.65 + 0.016 * cos(t * 0.7), 0.47 + 0.023 * sin(t)));
  float r = length(p);
  float d = r - 0.274;
  vec2 dir = p / max(0.001, r);
  vec2 sun = vec2(cos(t), sin(t));
  float lit = clamp(dot(dir, sun) * 0.5 + 0.5, 0.0, 1.0);
  float flame = noise(dir * 18.0 + vec2(0.0, t * 1.2));
  float rays = 0.5 + 0.3 * flame + 0.2 * noise(dir * 67.0 + t);
  float corona = rays * glow(d, 0.028 + 0.064 * lit) + 0.44 * glow(d, 0.20 + 0.10 * lit);
  vec3 ice = vec3(0.34, 0.52, 1.0);
  vec3 gold = vec3(1.0, 0.61, 0.32);
  vec3 tint = mix(ice, gold, smoothstep(0.45, 0.98, lit));
  vec3 night = vec3(0.023, 0.027, 0.080) + vec3(0.09, 0.09, 0.17) * glow(d, 0.52);
  night += 0.51 * starfield(at(uv, vec2(0.5)), 21.0, 17.0);
  vec3 day = vec3(0.85, 0.89, 0.99) - vec3(0.26, 0.24, 0.13) * glow(d, 0.34);
  vec3 sky = mix(night, day, u_light) + tint * corona * (0.32 + 0.52 * lit) * (1.0 - 0.51 * u_light);
  vec3 moon = mix(vec3(0.025, 0.033, 0.079), vec3(0.40, 0.48, 0.68), u_light);
  moon += tint * (0.09 + 0.25 * lit) * exp(min(0.0, d * 22.0));
  vec3 color = mix(sky, moon, edge(d));
  color += mix(tint, vec3(1.0), lit) * glow(d, 0.0025 + lit * 0.0014) * (0.29 + 0.68 * lit);
  vec2 flare = p - 0.275 * sun;
  color += gold * glow(length(flare), 0.034);
  color += vec3(1.0, 0.88, 0.65) * glow(length(flare * vec2(0.24, 2.3)), 0.011);
  landscape(color, uv);
}
