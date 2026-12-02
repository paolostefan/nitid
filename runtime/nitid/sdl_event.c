#include <SDL3/SDL.h>

#include <stdint.h>

// SDL_Event is a union; Nitid cannot spell a union member access. These
// helpers read the active member for the caller. The Nitid side declares the
// matching parameter as `Event *`, which is ABI-compatible with `void *`.
uint32_t nitid_sdl_event_type(const void *event) {
  return ((const SDL_Event *)event)->type;
}

int32_t nitid_sdl_event_key(const void *event) {
  return ((const SDL_Event *)event)->key.key;
}

float nitid_sdl_event_mouse_x(const void *event) {
  return ((const SDL_Event *)event)->motion.x;
}

float nitid_sdl_event_mouse_y(const void *event) {
  return ((const SDL_Event *)event)->motion.y;
}

uint8_t nitid_sdl_event_mouse_button(const void *event) {
  return ((const SDL_Event *)event)->button.button;
}
