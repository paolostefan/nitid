#include "nitid/arena.h"
#include <stdlib.h>
#include <string.h>

#define DEFAULT_CHUNK_SIZE (64 * 1024)

static nitid_arena_chunk_t *alloc_chunk(uint64_t capacity) {
  nitid_arena_chunk_t *chunk = (nitid_arena_chunk_t *)malloc(sizeof(nitid_arena_chunk_t) + capacity);
  if (!chunk) return NULL;
  chunk->next = NULL;
  chunk->capacity = capacity;
  chunk->offset = 0;
  return chunk;
}

void nitid_arena_init(nitid_arena_t *arena, uint64_t default_chunk_size) {
  if (!arena) return;
  if (default_chunk_size == 0) {
    default_chunk_size = DEFAULT_CHUNK_SIZE;
  }
  arena->default_chunk_size = default_chunk_size;
  arena->head = alloc_chunk(default_chunk_size);
  arena->current = arena->head;
}

void *nitid_arena_alloc(nitid_arena_t *arena, uint64_t size, uint64_t align) {
  if (!arena || size == 0) return NULL;
  if (align == 0) align = 8;

  if (!arena->current) {
    arena->head = alloc_chunk(arena->default_chunk_size > size ? arena->default_chunk_size : size);
    arena->current = arena->head;
    if (!arena->current) return NULL;
  }

  nitid_arena_chunk_t *cur = arena->current;
  uintptr_t current_ptr = (uintptr_t)(cur->data + cur->offset);
  uintptr_t aligned_ptr = (current_ptr + (align - 1)) & ~(align - 1);
  uint64_t padding = aligned_ptr - current_ptr;

  if (cur->offset + padding + size <= cur->capacity) {
    cur->offset += padding + size;
    return (void *)aligned_ptr;
  }

  uint64_t next_capacity = arena->default_chunk_size;
  if (size + align > next_capacity) {
    next_capacity = size + align;
  }

  if (cur->next) {
    if (cur->next->capacity >= size + align) {
      arena->current = cur->next;
      arena->current->offset = 0;
      return nitid_arena_alloc(arena, size, align);
    }
  }

  nitid_arena_chunk_t *new_chunk = alloc_chunk(next_capacity);
  if (!new_chunk) return NULL;

  new_chunk->next = cur->next;
  cur->next = new_chunk;
  arena->current = new_chunk;

  uintptr_t base_ptr = (uintptr_t)new_chunk->data;
  uintptr_t new_aligned_ptr = (base_ptr + (align - 1)) & ~(align - 1);
  uint64_t new_padding = new_aligned_ptr - base_ptr;
  new_chunk->offset = new_padding + size;

  return (void *)new_aligned_ptr;
}

void nitid_arena_reset(nitid_arena_t *arena) {
  if (!arena) return;
  for (nitid_arena_chunk_t *c = arena->head; c != NULL; c = c->next) {
    c->offset = 0;
  }
  arena->current = arena->head;
}

void nitid_arena_free(nitid_arena_t *arena) {
  if (!arena) return;
  nitid_arena_chunk_t *c = arena->head;
  while (c) {
    nitid_arena_chunk_t *next = c->next;
    free(c);
    c = next;
  }
  arena->head = NULL;
  arena->current = NULL;
}

void *nitid_arena_new(uint64_t default_chunk_size) {
  nitid_arena_t *arena = (nitid_arena_t *)malloc(sizeof(nitid_arena_t));
  if (!arena) return NULL;
  nitid_arena_init(arena, default_chunk_size);
  if (!arena->head) {
    free(arena);
    return NULL;
  }
  return arena;
}

void nitid_arena_destroy(void *arena) {
  if (!arena) return;
  nitid_arena_free((nitid_arena_t *)arena);
  free(arena);
}
