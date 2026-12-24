float grove(vec2 p, float seed, float spacing, float width, float mist) {
  float column = floor(p.x / spacing + seed);
  vec4 tree = field(vec2(column, seed));
  float x = (fract(p.x / spacing + seed) - 0.5) * spacing;
  x += ((tree.b - 0.5) * 0.49 + (tree.a - 0.5) * 0.17 * p.y) * spacing;
  float thick = width * (0.50 + 0.92 * tree.r) * (1.0 - 0.49 * p.y);
  float trees = edge(abs(x + 0.043 * spacing * sin(7.5 * p.y + 13.0 * tree.b)) - thick);
  return trees * smoothstep(0.0, mist, p.y - tree.g * mist * 0.45);
}

float leaves(vec2 p, float seed) {
  vec2 winds = vec2(0.025 * sin(0.27 * u_time + 2.8 * p.x + seed), 0.0);
  vec2 q = (p + winds) * vec2(4.0, 6.0) + seed;
  return 0.28 * noise(q) + 0.102 * noise(2.27 * q)
    + 0.069 * noise(7.17 * q) + 0.038 * noise(17.25 * q);
}

float bough(vec2 p, float slope, float span) {
  float part = p.x / span;
  float y = p.y - slope * p.x + 0.023 * sin(4.0 * part);
  float taper = max(1.0 - part, 0.0);
  return max(abs(y) - 0.028 * taper * taper - 0.002, max(-p.x, p.x - span));
}

float tree(vec2 p, float rise, float lean, float size) {
  float px = 1.0 / u_resolution.y;
  float y = p.y;
  p.x += lean * y + 0.012 * sin(y * 10.0) + 0.003 * cos(y * 18.0);
  float thick = size * (0.046 - 0.027 * y + 0.067 * exp(-abs(y - 0.13) * 21.0));
  float stem = abs(p.x) - thick;
  if (y < rise - 0.032 || stem < -px) return edge(stem);
  if (abs(p.x) > 0.84 * size) return 0.0;
  p.x /= size;
  p.y -= rise;
  float limb = min(bough(p, 0.41, 0.46), bough(vec2(-p.x, p.y - 0.035), 0.60, 0.22));
  limb = min(limb, bough(p - vec2(0.083, 0.014), 0.71, 0.26));
  limb = min(limb, bough(p - vec2(0.225, 0.071), 0.10, 0.16) * 1.25);
  float joint = length((p - vec2(0.034, 0.010)) * vec2(0.69, 1.0)) - 0.028;
  float blend = clamp(0.5 - 16.0 * (stem - limb), 0.0, 1.0);
  limb = min(joint, mix(limb, stem, blend) - 0.03125 * blend * (1.0 - blend));
  vec2 q = p + vec2(0.008 * sin(u_time * 0.34 + 5.0 * p.x), rise);
  float twig = noise(q * vec2(42.0, 28.0)) + 0.72 * noise(q * vec2(104.0, 89.0));
  float crown = leaves(q, rise * 15.0) + 0.077 * twig - 0.32;
  float lower = 0.082 + 0.053 * sin(14.0 * p.x + 1.6) + 0.095 * abs(p.x);
  float canopy = max(lower - p.y, abs(p.x - 0.09) - 0.36) - crown;
  float cluster = length((p - vec2(0.368, 0.153)) * vec2(0.84, 1.35)) - 0.089 - crown;
  return edge(min(limb, min(canopy, cluster)));
}

float grass(vec2 p, float h) {
  float u = p.x * 126.0 + 1.65 * h * sin(p.x * 7.0 + 0.39 * u_time);
  vec4 blade = field(vec2(floor(u), 15.0));
  float height = 0.005 + 0.032 * blade.r * blade.r;
  float t = clamp(h / height, 0.0, 1.0);
  float x = abs(fract(u) - 0.5 + 0.78 * (blade.g - 0.5) * t);
  float stalk = edge(max((x - 0.34 * (1.0 - t)) / 126.0, h - height));
  float tufts = noise(vec2(p.x * 52.0, 0.11 * u_time)) + 0.37 * noise(p * 147.0);
  return max(stalk, edge(h - 0.027 * (tufts - 0.42)));
}

void main() {
  vec2 uv = gl_FragCoord.xy / u_resolution;
  vec2 p = at(uv, vec2(0.5, 0.0));
  float t = u_time * 0.12;
  float x = uv.x;
  vec3 dark = mix(vec3(0.027, 0.037, 0.081), vec3(0.196, 0.321, 0.413), u_light);
  vec3 moss = mix(vec3(0.025, 0.094, 0.132), vec3(0.28, 0.54, 0.56), u_light);
  vec3 blue = mix(vec3(0.068, 0.207, 0.274), vec3(0.39, 0.621, 0.69), u_light);
  vec3 gold = mix(vec3(1.0, 0.71, 0.39), vec3(1.0, 0.90, 0.61), u_light);
  vec3 mist = mix(blue, u_accent, 0.275);
  vec2 d = at(uv, vec2(0.662, 0.763));
  float r = length(d);
  float floorY = 0.075 + 0.49 * pow(abs(x - 0.58), 1.7) + 0.034 * sin(x * 14.0);
  float height = p.y - floorY;
  float clearing = glow(d.x, 0.225);
  float shade = smoothstep(0.32, 0.88, p.y);
  float fog = 0.047 * noise(vec2(p.x * 3.3 + t * 0.19, p.y * 6.3));

  vec3 color = mix(mist, blue, shade) + vec3(0.015, 0.084, 0.055) * (1.0 - shade);
  color = mix(color, gold, (0.22 + 0.60 * clearing) * smoothstep(0.08, 0.72, p.y));
  color = mix(color, blue, (0.36 - 0.21 * clearing) * grove(p, 12.0, 0.038, 0.0035, 0.6));
  color = mix(color, moss, (0.44 - 0.14 * clearing) * grove(p, 6.0, 0.086, 0.012, 0.49));
  float foliage = p.y - 0.82 + leaves(p, 5.0) - 0.31 * clearing;
  color = mix(color, mix(moss, blue, 0.25), 0.74 * edge(-foliage));
  color = mix(color, dark, (0.79 - 0.56 * clearing) * grove(p, 4.0, 0.197, 0.018, 0.46));
  float ridge = 0.163 + 0.136 * abs(x - 0.5) + 0.053 * sin(10.0 * x + 1.57)
    + 0.014 * noise(vec2(24.0 * p.x, 14.0)) + 0.007 * noise(vec2(65.0 * p.x, 1.0));
  color = mix(color, moss, edge(p.y - ridge) * 0.79);
  color += vec3(0.65, 0.9, 0.96) * fog * (0.32 + glow(height - 0.137, 0.11));

  // The moving canopy splits a single light source into shafts.
  float shaft = (d.x - 0.214 + 0.009 * sin(t * 0.77)) / (1.065 - uv.y);
  float q = shaft * 4.1 + 0.125 * sin(t * 0.6 + shaft * 5.0);
  float gaps = noise(vec2(q + 17.0, t * 0.75));
  float fine = noise(vec2(shaft * 21.7, 37.0 + t * 0.58));
  float veil = glow(shaft + 1.28 + 0.034 * sin(t * 0.37), 0.18)
    + glow(shaft + 0.61 - 0.023 * cos(t), 0.095);
  float rays = 0.044 + 0.56 * gaps * gaps + 0.53 * pow(fine, 4.0) + 0.27 * veil;
  float volume = glow(shaft + 0.76, 0.49) * glow(r, 0.78);
  vec3 sun = mix(gold, vec3(1.0, 0.92, 0.73), 0.45);
  float light = (0.073 + 0.92 * rays) * volume + 0.26 * glow(r, 0.21) + 0.75 * glow(r, 0.040);
  color += sun * light * (1.0 - 0.55 * u_light);
  vec2 drift = vec2(sin(t) * 0.024, 0.048 * t);
  color += sun * starfield(p - drift, 16.0, 30.0) * (0.09 + 1.18 * volume);

  float trunk = max(tree(at(uv, vec2(0.106, 0.0)), 0.582, 0.034, 1.14),
    tree(vec2(-1.0, 1.0) * at(uv, vec2(0.915, 0.0)), 0.547, 0.054, 0.813));
  float ground = height - 0.019 * noise(vec2(p.x * 72.0, 0.0));
  float brush = ground < 0.060 && ground > -0.02 ? grass(p, ground) : 0.0;
  color *= 0.74 + 0.26 * smoothstep(0.0, 0.10, ground);
  vec3 bark = dark + 0.09 * vec3(0.05, 0.59, 0.65) * smoothstep(0.27, 0.75, p.y);
  color = mix(color, bark, max(trunk, max(brush, edge(ground))));
  illuminated(color, uv);
}
