#include "nitid_test.h"
#include "nitid/arena.h"
#include <string.h>

static void test_arena_alloc_and_reset(void) {
  nitid_arena_t arena;
  nitid_arena_init(&arena, 1024);

  void *p1 = nitid_arena_alloc(&arena, 128, 8);
  ASSERT_NOT_NULL(p1);

  void *p2 = nitid_arena_alloc(&arena, 256, 8);
  ASSERT_NOT_NULL(p2);
  ASSERT((uintptr_t)p2 >= (uintptr_t)p1 + 128);

  memset(p1, 0xAA, 128);
  memset(p2, 0xBB, 256);

  nitid_arena_reset(&arena);

  void *p3 = nitid_arena_alloc(&arena, 64, 8);
  ASSERT_NOT_NULL(p3);
  ASSERT(p1 == p3);

  nitid_arena_free(&arena);
}

static void test_arena_chunk_growth(void) {
  nitid_arena_t arena;
  nitid_arena_init(&arena, 64);

  void *p1 = nitid_arena_alloc(&arena, 40, 8);
  ASSERT_NOT_NULL(p1);

  void *p2 = nitid_arena_alloc(&arena, 40, 8);
  ASSERT_NOT_NULL(p2);
  ASSERT(p2 != p1);

  nitid_arena_free(&arena);
}

static void test_arena_alignment(void) {
  nitid_arena_t arena;
  nitid_arena_init(&arena, 256);

  void *p1 = nitid_arena_alloc(&arena, 1, 1);
  ASSERT_NOT_NULL(p1);

  void *p2 = nitid_arena_alloc(&arena, 16, 16);
  ASSERT_NOT_NULL(p2);
  ASSERT(((uintptr_t)p2 % 16) == 0);

  nitid_arena_free(&arena);
}

static void test_arena_reset_keeps_chunks(void) {
  nitid_arena_t arena;
  nitid_arena_init(&arena, 64);

  for (int i = 0; i < 16; i++) {
    ASSERT_NOT_NULL(nitid_arena_alloc(&arena, 32, 8));
  }
  ASSERT(arena.head->next != NULL);

  nitid_arena_reset(&arena);
  ASSERT(arena.current == arena.head);
  ASSERT_EQ(arena.head->offset, 0);

  nitid_arena_free(&arena);
}

void register_arena_tests(void) {
  RUN_TEST(arena_alloc_and_reset);
  RUN_TEST(arena_chunk_growth);
  RUN_TEST(arena_alignment);
  RUN_TEST(arena_reset_keeps_chunks);
}
