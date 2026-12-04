#include <glad/gl.h>
#include <SDL3/SDL.h>

// The vendored glad build targets the compatibility profile 2.1, so vertex
// array objects and framebuffer objects (GL 3.0) are not in its table. Load
// those entry points directly from the driver, with the ARB/EXT spellings as
// fallbacks for 2.1 contexts that expose the extensions.
typedef void (*NitidGenVertexArrays)(GLsizei, GLuint *);
typedef void (*NitidBindVertexArray)(GLuint);
typedef void (*NitidDeleteVertexArrays)(GLsizei, const GLuint *);
typedef void (*NitidGenFramebuffers)(GLsizei, GLuint *);
typedef void (*NitidBindFramebuffer)(GLenum, GLuint);
typedef void (*NitidDeleteFramebuffers)(GLsizei, const GLuint *);
typedef void (*NitidFramebufferTexture2D)(GLenum, GLenum, GLenum, GLuint, GLint);
typedef GLenum (*NitidCheckFramebufferStatus)(GLenum);

static NitidGenVertexArrays nitid_glGenVertexArrays = NULL;
static NitidBindVertexArray nitid_glBindVertexArray = NULL;
static NitidDeleteVertexArrays nitid_glDeleteVertexArrays = NULL;
static NitidGenFramebuffers nitid_glGenFramebuffers = NULL;
static NitidBindFramebuffer nitid_glBindFramebuffer = NULL;
static NitidDeleteFramebuffers nitid_glDeleteFramebuffers = NULL;
static NitidFramebufferTexture2D nitid_glFramebufferTexture2D = NULL;
static NitidCheckFramebufferStatus nitid_glCheckFramebufferStatus = NULL;

static void *nitid_gl_proc(const char *core, const char *fallback) {
    void *p = (void *)SDL_GL_GetProcAddress(core);
    if (!p && fallback) {
        p = (void *)SDL_GL_GetProcAddress(fallback);
    }
    return p;
}

static void nitid_load_gl30(void) {
    nitid_glGenVertexArrays = (NitidGenVertexArrays)nitid_gl_proc("glGenVertexArrays", NULL);
    nitid_glBindVertexArray = (NitidBindVertexArray)nitid_gl_proc("glBindVertexArray", NULL);
    nitid_glDeleteVertexArrays = (NitidDeleteVertexArrays)nitid_gl_proc("glDeleteVertexArrays", NULL);
    nitid_glGenFramebuffers = (NitidGenFramebuffers)nitid_gl_proc("glGenFramebuffers", "glGenFramebuffersEXT");
    nitid_glBindFramebuffer = (NitidBindFramebuffer)nitid_gl_proc("glBindFramebuffer", "glBindFramebufferEXT");
    nitid_glDeleteFramebuffers = (NitidDeleteFramebuffers)nitid_gl_proc("glDeleteFramebuffers", "glDeleteFramebuffersEXT");
    nitid_glFramebufferTexture2D = (NitidFramebufferTexture2D)nitid_gl_proc("glFramebufferTexture2D", "glFramebufferTexture2DEXT");
    nitid_glCheckFramebufferStatus = (NitidCheckFramebufferStatus)nitid_gl_proc("glCheckFramebufferStatus", "glCheckFramebufferStatusEXT");
}

// SDL_GL_GetProcAddress is a void* (*)(const char*); GLADloadfunc is the same
// shape under another name. This cast is the one Nitid cannot spell.
int nitid_glad_load(void) {
    int ok = gladLoadGL((GLADloadfunc) SDL_GL_GetProcAddress);
    nitid_load_gl30();
    return ok;
}

// The macro is not a symbol. Undefine it, then define a real callable one.
#undef glClear
void glClear(GLbitfield mask) { glad_glClear(mask); }

#undef glClearColor
void glClearColor(GLfloat r, GLfloat g, GLfloat b, GLfloat a) {
    glad_glClearColor(r, g, b, a);
}

#undef glGenBuffers
void glGenBuffers(GLsizei n, GLuint * buffers) {
  glad_glGenBuffers(n, buffers);
}

#undef glBindBuffer
void glBindBuffer(GLenum target, GLuint buffer) {
  glad_glBindBuffer(target, buffer);
}

#undef glBufferData
void glBufferData(GLenum target, GLsizeiptr size, const void * data, GLenum usage) {
  glad_glBufferData(target, size, data, usage);
}

#undef glVertexAttribPointer
void glVertexAttribPointer(GLuint index, GLint size, GLenum type, GLboolean normalized, GLsizei stride, const void * pointer) {
  glad_glVertexAttribPointer(index, size, type, normalized, stride, pointer);
}

// With a VBO bound, glVertexAttribPointer's last argument is a byte OFFSET into
// that buffer, not a host pointer. Nitid cannot spell an int->pointer cast, so
// this helper absorbs it (the same seam as nitid_shader_source below).
void nitid_vertex_attrib_offset(GLuint index, GLint size, GLenum type,
                                GLboolean normalized, GLsizei stride, GLintptr offset) {
  glad_glVertexAttribPointer(index, size, type, normalized, stride, (const void *)offset);
}

#undef glCreateShader
GLuint glCreateShader(GLenum type) {
  return glad_glCreateShader(type);
}

#undef glShaderSource
void glShaderSource(GLuint shader, GLsizei count, const GLchar *const* string, const GLint * length) {
  glad_glShaderSource(shader, count, string, length);
}

#undef glDrawArrays
void glDrawArrays(GLenum mode, GLint first, GLsizei count) {
  glad_glDrawArrays(mode, first, count);
}

#undef glCompileShader
void glCompileShader(GLuint shader) { glad_glCompileShader(shader); }

#undef glGetShaderiv
void glGetShaderiv(GLuint shader, GLenum pname, GLint *params) {
    glad_glGetShaderiv(shader, pname, params);
}

#undef glGetShaderInfoLog
void glGetShaderInfoLog(GLuint shader, GLsizei bufSize, GLsizei *length, GLchar *infoLog) {
    glad_glGetShaderInfoLog(shader, bufSize, length, infoLog);
}

#undef glCreateProgram
GLuint glCreateProgram(void) { return glad_glCreateProgram(); }

#undef glAttachShader
void glAttachShader(GLuint program, GLuint shader) { glad_glAttachShader(program, shader); }

#undef glBindAttribLocation
void glBindAttribLocation(GLuint program, GLuint index, const GLchar *name) {
    glad_glBindAttribLocation(program, index, name);
}

#undef glLinkProgram
void glLinkProgram(GLuint program) { glad_glLinkProgram(program); }

#undef glGetProgramiv
void glGetProgramiv(GLuint program, GLenum pname, GLint *params) {
    glad_glGetProgramiv(program, pname, params);
}

#undef glGetProgramInfoLog
void glGetProgramInfoLog(GLuint program, GLsizei bufSize, GLsizei *length, GLchar *infoLog) {
    glad_glGetProgramInfoLog(program, bufSize, length, infoLog);
}

#undef glUseProgram
void glUseProgram(GLuint program) { glad_glUseProgram(program); }

#undef glDeleteShader
void glDeleteShader(GLuint shader) { glad_glDeleteShader(shader); }

#undef glDeleteProgram
void glDeleteProgram(GLuint program) { glad_glDeleteProgram(program); }

#undef glGetUniformLocation
GLint glGetUniformLocation(GLuint program, const GLchar *name) {
    return glad_glGetUniformLocation(program, name);
}
#undef glUniform1f
void glUniform1f(GLint location, GLfloat v0) { glad_glUniform1f(location, v0); }

#undef glUniform1i
void glUniform1i(GLint location, GLint v0) { glad_glUniform1i(location, v0); }

#undef glUniform2f
void glUniform2f(GLint location, GLfloat v0, GLfloat v1) {
  glad_glUniform2f(location, v0, v1);
}

#undef glEnableVertexAttribArray
void glEnableVertexAttribArray(GLuint index) { glad_glEnableVertexAttribArray(index); }

#undef glReadPixels
void glReadPixels(GLint x, GLint y, GLsizei width, GLsizei height,
                  GLenum format, GLenum type, void *pixels) {
  glad_glReadPixels(x, y, width, height, format, type, pixels);
}

#undef glDeleteBuffers
void glDeleteBuffers(GLsizei n, const GLuint *buffers) {
  glad_glDeleteBuffers(n, buffers);
}

#undef glGenVertexArrays
void glGenVertexArrays(GLsizei n, GLuint *arrays) {
  if (nitid_glGenVertexArrays) nitid_glGenVertexArrays(n, arrays);
}

#undef glBindVertexArray
void glBindVertexArray(GLuint array) {
  if (nitid_glBindVertexArray) nitid_glBindVertexArray(array);
}

#undef glDeleteVertexArrays
void glDeleteVertexArrays(GLsizei n, const GLuint *arrays) {
  if (nitid_glDeleteVertexArrays) nitid_glDeleteVertexArrays(n, arrays);
}

#undef glGenTextures
void glGenTextures(GLsizei n, GLuint *textures) {
  glad_glGenTextures(n, textures);
}

#undef glBindTexture
void glBindTexture(GLenum target, GLuint texture) {
  glad_glBindTexture(target, texture);
}

#undef glDeleteTextures
void glDeleteTextures(GLsizei n, const GLuint *textures) {
  glad_glDeleteTextures(n, textures);
}

#undef glTexImage2D
void glTexImage2D(GLenum target, GLint level, GLint internalformat,
                  GLsizei width, GLsizei height, GLint border, GLenum format,
                  GLenum type, const void *pixels) {
  glad_glTexImage2D(target, level, internalformat, width, height, border,
                    format, type, pixels);
}

#undef glTexParameteri
void glTexParameteri(GLenum target, GLenum pname, GLint param) {
  glad_glTexParameteri(target, pname, param);
}

#undef glGenFramebuffers
void glGenFramebuffers(GLsizei n, GLuint *framebuffers) {
  if (nitid_glGenFramebuffers) nitid_glGenFramebuffers(n, framebuffers);
}

#undef glBindFramebuffer
void glBindFramebuffer(GLenum target, GLuint framebuffer) {
  if (nitid_glBindFramebuffer) nitid_glBindFramebuffer(target, framebuffer);
}

#undef glDeleteFramebuffers
void glDeleteFramebuffers(GLsizei n, const GLuint *framebuffers) {
  if (nitid_glDeleteFramebuffers) nitid_glDeleteFramebuffers(n, framebuffers);
}

#undef glFramebufferTexture2D
void glFramebufferTexture2D(GLenum target, GLenum attachment,
                            GLenum textarget, GLuint texture, GLint level) {
  if (nitid_glFramebufferTexture2D) {
    nitid_glFramebufferTexture2D(target, attachment, textarget, texture, level);
  }
}

#undef glCheckFramebufferStatus
GLenum glCheckFramebufferStatus(GLenum target) {
  if (nitid_glCheckFramebufferStatus) {
    return nitid_glCheckFramebufferStatus(target);
  }
  return 0;
}

// glShaderSource takes const char ** - Nitid can't spell that yet
void nitid_shader_source(GLuint shader, const char *src) {
  glad_glShaderSource(shader, 1, &src, NULL);
}

// Load a shader from disk and hand it to glShaderSource. SDL owns the read;
// the buffer must stay alive until the source call returns.
int nitid_load_shader_file(GLuint shader, const char *path) {
  size_t size = 0;
  void *data = SDL_LoadFile(path, &size);
  if (!data) {
    return 0;
  }
  const char *src = (const char *)data;
  glad_glShaderSource(shader, 1, &src, NULL);
  SDL_free(data);
  (void)size;
  return 1;
}
