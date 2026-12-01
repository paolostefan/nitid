# Nitid examples

Runnable programs that show what Nitid looks like in practice. The `samples/` directory is the compiler's test
corpus; this directory is the gallery.

```bash
cargo run -- examples/hello.nt --run
cargo run -- examples/fire.nt --run          # needs SDL3
cargo run -- examples/gl_triangle.nt --run   # needs SDL3 + OpenGL
```

`--run` transpiles the file, builds it with CMake and starts the binary. To inspect the generated C first:

```bash
cargo run -- examples/fire.nt --emit-c
```

## hello.nt

Implicit `main`, a `for` loop and `printf`. No libraries.

## fire.nt

![Animated fire effect](../assets/fire.gif)

The classic demoscene fire, in about 130 lines:

- a `u8` heat buffer, seeded at the bottom row and propagated upwards with an LCG and a little decay;
- a 256-entry palette built at startup, turned into `ARGB8888` pixels;
- an SDL3 streaming texture, stretched to a 640×480 window.

No shaders and no OpenGL: this is plain CPU work, which makes it a good tour of pointers, `unsafe` stores and
FFI declarations.

## gl_triangle.nt

![Gradient triangle rendered with OpenGL](../assets/gl-triangle.png)

SDL3 creates the window and the OpenGL context, the runtime's glad shim loads the entry points, and the shaders are
written in Nitid string literals. The fragment shader animates the vertex colours with a `uTime` uniform.

## Regenerating the images

The screenshots come from the examples themselves, rendered with the offscreen SDL video driver. They are committed
under `assets/` and only need refreshing when an example changes visually.
