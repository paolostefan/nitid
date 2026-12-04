#ifndef NITID_ARENA_H
#define NITID_ARENA_H

#include <stddef.h>
#include <stdint.h>

typedef struct nitid_arena_chunk {
  struct nitid_arena_chunk *next;
  uint64_t capacity;
  uint64_t offset;
  uint8_t data[];
} nitid_arena_chunk_t;

typedef struct nitid_arena {
  nitid_arena_chunk_t *head;
  nitid_arena_chunk_t *current;
  uint64_t default_chunk_size;
} nitid_arena_t;

void nitid_arena_init(nitid_arena_t *arena, uint64_t default_chunk_size);
void *nitid_arena_alloc(nitid_arena_t *arena, uint64_t size, uint64_t align);
void nitid_arena_reset(nitid_arena_t *arena);
void nitid_arena_free(nitid_arena_t *arena);

/* Heap-allocated wrapper used by the Nitid `gfx.Arena` type. */
void *nitid_arena_new(uint64_t default_chunk_size);
void nitid_arena_destroy(void *arena);

#endif
