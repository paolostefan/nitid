#version 120

attribute vec2 pos;
attribute vec3 col;

uniform float uMouseX;

varying vec3 vCol;

void main() {
  vec2 p = pos;
  p.x = p.x + uMouseX * 0.25;
  gl_Position = vec4(p, 0.0, 1.0);
  vCol = col;
}
