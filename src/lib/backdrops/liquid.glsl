vec3 studio(vec2 p, float t) {
  vec3 ice = vec3(0.13, 0.83, 0.96);
  vec3 rose = vec3(1.0, 0.38, 0.40);
  vec3 violet = mix(vec3(0.30, 0.22, 0.89), u_accent, 0.68);
  vec3 blue = mix(vec3(0.021, 0.020, 0.086), vec3(0.84, 0.91, 1.0), u_light);
  vec2 a = p + vec2(0.39 + 0.13 * sin(t), -0.09);
  vec2 b = p - vec2(0.54, 0.17 * cos(0.81 * t));
  float warm = 0.5 + 0.5 * sin(2.0 * p.x - t * 0.49);
  vec3 tint = mix(rose, violet, warm);
  float caustic = 0.12 * sin(2.8 * p.x + 0.79 * t) + 0.18 * p.x;
  vec3 glowA = mix(tint, vec3(0.92, 0.49, 0.75), 0.17) * glow(length(a), 0.42);
  vec3 glowB = mix(ice, u_accent, 0.28) * glow(length(b), 0.34);
  vec3 light = mix(tint, ice, smoothstep(-0.2, 0.34, p.x));
  vec3 wash = 0.36 * glowA + 0.37 * glowB + 0.215 * light * glow(p.y - caustic, 0.14);
  return mix(blue + wash, blue - wash.gbr * 0.56 + 0.027 * light, u_light);
}

vec3 lens(vec3 color, vec2 p, float t, float radius, float width, float height, float phase) {
  float a = -0.65 + 0.16 * sin(t * 0.63 + phase);
  float c = cos(a);
  float s = sin(a);
  p = mat2(c, s, -s, c) * p;
  vec2 q = vec2(p.x * 0.60, p.y);
  q.y += 0.15 * sin(3.9 * p.x + t + phase) + 0.066 * sin(5.2 * p.x - 0.72 * t);
  q.x += 0.11 * sin(p.y * 3.1 + t * 0.76);
  q.y -= height;
  float r = length(q);
  float band = width * (1.0 + 0.42 * cos(3.1 * p.x + phase - t));
  float dist = r - radius;
  float x = dist / band;
  float edgeDist = abs(dist) - band;
  vec3 pearl = mix(vec3(0.56, 0.84, 1.0), vec3(1.0, 0.61, 0.43), 0.5 + 0.5 * cos(p.x * 6.6 + t));
  float aa = 1.15 / u_resolution.y;
  color = color * (1.0 - 0.26 * glow(edgeDist, 0.079)) + 0.027 * pearl * glow(edgeDist, 0.033);
  if (edgeDist > aa) return color;

  float z = sqrt(max(1.0 - x * x, 0.0));
  vec2 n = x * q / max(r, 0.001);
  vec2 shift = n * (0.38 + 0.43 * z);
  vec3 refraction = studio(p - shift, t);
  vec3 rim = mix(vec3(0.19, 0.74, 1.0), vec3(0.96, 0.40, 0.77), 0.5 + 0.5 * sin(t + 4.4 * p.x));
  float fresnel = pow(1.0 - z, 2.0);
  float shine = dot(n, vec2(0.4, 0.91)) + 0.12 * sin(p.x * 3.0 + t);
  float pixel = aa / band;
  float glint = 0.22 * glow(shine - 0.64, 0.05)
    + 0.39 * glow(shine - 0.67, max(0.011, pixel));
  float rimLight = glow(x - 0.85, 0.043) * 0.56 + glow(x + 0.9, 0.034) * 0.65;
  float shadow = 0.26 * glow(x + 0.77, 0.081) + 0.42 * glow(x - 0.88, 0.16);
  vec3 glass = mix(refraction, color, 0.29) * (0.44 + 0.61 * z - shadow);
  vec3 tint = mix(rim, pearl, smoothstep(0.1, 0.95, abs(shine)));
  glass += tint * (0.065 + 0.18 * fresnel + rimLight) * (1.0 - 0.22 * u_light);
  glass += pearl * (glint + 0.1 * glow(shine, 0.28));
  glass += vec3(0.88, 0.95, 1.0) * (0.29 + 0.56 * glow(shine + 0.11, 0.35))
    * glow(edgeDist + 0.0015, max(0.0019, aa));
  return mix(color, glass, 1.0 - smoothstep(-aa, aa, edgeDist));
}

void main() {
  vec2 uv = gl_FragCoord.xy / u_resolution;
  vec2 p = at(uv, vec2(0.5));
  float t = u_time * 0.073 + 1.56;
  vec3 color = studio(p, t);
  color = lens(color, p.yx * vec2(1.0, -1.0), t, 0.43, 0.165, 0.21, 2.4);
  color = lens(color, p, t, 0.54, 0.22, -0.52, 0.0);
  illuminated(color, uv);
}
