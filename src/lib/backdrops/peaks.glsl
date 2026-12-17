float treeline(float x, float height, float layer) {
  float spacing = 125.0 - 25.0 * layer;
  float cell = x * spacing;
  vec4 tree = field(vec2(floor(cell), 2.0));
  float h = (0.32 + 0.68 * tree.r) * (layer * layer * 0.008);
  float y = height / h;
  float branch = fract(y * (4.0 + 2.0 * tree.b) + tree.a);
  float taper = (1.0 - y) * (0.53 - 0.19 * branch);
  float trunk = 0.5 + (tree.g - 0.5) * 0.3;
  float side = abs(fract(cell) - trunk) - taper;
  return edge(max(side / spacing, height - h));
}

void main() {
  vec2 uv = gl_FragCoord.xy / u_resolution;
  vec2 p = at(uv, vec2(0.5, 0.0));
  float t = u_time * 0.055;
  float r = length(at(uv, vec2(0.32, 0.63)));
  vec3 dawn = vec3(1.0, 0.72, 0.51);
  vec3 mist = mix(vec3(0.31, 0.55, 0.66), vec3(0.85, 0.90, 0.87), u_light);
  vec3 sky = mix(mist, mix(vec3(0.055, 0.098, 0.22), vec3(0.51, 0.72, 0.89), u_light),
    smoothstep(0.35, 0.94, uv.y));
  sky += dawn * glow(r, 0.29) * mix(0.45, 0.20, u_light);
  sky = mix(sky, vec3(1.0, 0.92, 0.78), edge(r - 0.085));
  float cloud = fbm(p * vec2(2.0, 17.0) + vec2(t * 0.58, 1.9));
  sky = mix(sky, mist + 0.12, smoothstep(0.44, 0.78, cloud) * 0.56);
  vec3 forest = mix(vec3(0.012, 0.060, 0.10), vec3(0.21, 0.43, 0.50), u_light);
  for (int i = 0; i < 4; i++) {
    float layer = float(i);
    // Above this ridge even the tallest trees in the remaining layers are out of reach.
    if (uv.y > 0.73 - layer * 0.12) break;
    float slope = 0.10 * sin(p.x * (4.0 + layer) + 4.0 * layer - 1.3);
    float base = 0.41 - 0.143 * layer + slope;
    float high = base + ridge(p.x + layer * 1.3, layer + 6.1);
    float depth = high - uv.y;
    float fog = smoothstep(-0.03, 0.19, base + 0.10 - uv.y + 0.16 * (cloud - 0.5));
    vec3 hill = mix(mist, forest, 0.35 + layer * 0.21);
    hill = mix(hill, mist, fog * (0.62 - layer * 0.12));
    float mask = edge(-depth);
    if (i > 0 && depth < 0.008 && depth > -0.08) {
      mask = max(mask, treeline(p.x + layer * 3.4, -depth, layer));
    }
    hill += dawn * glow(r, 0.21) * (0.22 - 0.07 * layer);
    sky = mix(sky, hill, mask);
  }
  landscape(sky, uv);
}
