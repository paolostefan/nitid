#version 120

uniform float uTime;

varying vec3 vCol;

void main() {
  float t = uTime;
  vec3 anim = vCol * (0.5 + 0.5 * sin(t + vCol));
  gl_FragColor = vec4(anim, 1.0);
}
