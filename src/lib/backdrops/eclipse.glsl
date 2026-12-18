void main() {
  vec2 uv = gl_FragCoord.xy / u_resolution;
  vec2 p = at(uv, vec2(0.63, 0.48));
  float t = u_time * 0.12;
  vec2 sun = vec2(cos(t), sin(t));
  float r = length(p);
  float outer = r - 0.25;
  float inner = length(p + sun * 0.034) - 0.247;
  vec3 blue = mix(vec3(0.29, 0.43, 0.95), vec3(0.58, 0.69, 1.0), u_light);
  vec3 gold = vec3(1.0, 0.62, 0.38);
  vec3 sky = mix(vec3(0.031, 0.028, 0.094), vec3(0.88, 0.89, 0.99), u_light);
  float side = smoothstep(-0.15, 0.29, dot(p, sun));
  vec3 tint = mix(blue, gold, side);
  sky += tint * glow(outer, 0.143) * (0.43 - u_light * 0.28);
  sky += 0.46 * starfield(p, 14.0, 17.0);
  vec3 rim = mix(tint, vec3(1.0, 0.92, 0.76), side * 0.91);
  vec3 color = mix(sky, rim, edge(outer));
  vec3 moon = mix(vec3(0.047, 0.041, 0.13), vec3(0.33, 0.39, 0.64), u_light);
  moon += tint * glow(inner, 0.084) * 0.14;
  color = mix(color, moon, edge(inner));
  color += tint * (0.16 * glow(inner, 0.013) + 0.44 * line(inner, 0.0017));
  float rings = line(r - 0.328, 0.00094) + line(r - 0.346, 0.0008);
  color += mix(blue, vec3(1.0), u_light) * 0.39 * rings;
  vec2 flare = p - 0.328 * sun;
  vec2 planet = p + 0.346 * sun;
  color = mix(color, vec3(1.0, 0.93, 0.78), sparkle(flare, 0.035));
  color = mix(color, blue, edge(length(planet) - 0.016));
  landscape(color, uv);
}
