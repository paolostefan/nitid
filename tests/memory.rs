/// Integration tests for the MEM-1 block-scoped destructor (`drop`) support.
///
/// The language surface is small: `impl T { fn drop { ... } }` is called on
/// every local `T` when its scope exits. These tests inspect the generated C
/// because the transpiler is the product; a drop that is emitted in the wrong
/// place is a memory-safety bug even when the program happens to compile.
fn generated_c(source: &str) -> String {
  let (_, files, _) =
      nitid::compile_source("memory_test.nt", source).expect("source should compile");
  assert_eq!(files.len(), 1, "expected exactly one generated C file");
  files[0].content.clone()
}

fn assert_in_order(haystack: &str, needles: &[&str]) {
  let mut cursor = 0;
  for needle in needles {
    let found = haystack[cursor..]
        .find(needle)
        .unwrap_or_else(|| panic!("missing `{}` after byte {}", needle, cursor));
    cursor += found + needle.len();
  }
}

const RESOURCE: &str = r#"
struct Res {
  id: i32;
};

impl Res {
  fn drop {
    printf("drop %d\n", self.id);
  }
};
"#;

#[test]
fn scope_exit_drops_in_reverse_declaration_order() {
  let source = format!(
    "{}
fn main {{
  a := Res{{ id: 1 }};
  b := Res{{ id: 2 }};
  {{
    c := Res{{ id: 3 }};
  }}
}}
",
    RESOURCE
  );
  let c = generated_c(&source);

  // The inner block drops `c`; the function scope then drops `b`, then `a`.
  assert_in_order(
    &c,
    &["Res_drop(&c);", "Res_drop(&b);", "Res_drop(&a);"],
  );
}

#[test]
fn return_drops_before_leaving_and_keeps_the_value() {
  let source = format!(
    "{}
fn pick -> i32 {{
  r := Res{{ id: 7 }};
  return r.id;
}}
",
    RESOURCE
  );
  let c = generated_c(&source);

  // The returned field is copied into a temporary, then the destructor runs,
  // then the temporary is returned. Dropping first would read freed storage.
  assert_in_order(
    &c,
    &[
      "i32 _nitid_ret0 = r.id;",
      "Res_drop(&r);",
      "return _nitid_ret0;",
    ],
  );
}

#[test]
fn break_and_continue_drop_loop_locals() {
  let source = format!(
    "{}
fn main {{
  i := 0;
  while (i < 4) {{
    r := Res{{ id: i }};
    i = i + 1;
    if (i == 2) {{
      continue;
    }}
    if (i == 3) {{
      break;
    }}
  }}
}}
",
    RESOURCE
  );
  let c = generated_c(&source);

  assert_in_order(
    &c,
    &["Res_drop(&r);", "continue;", "Res_drop(&r);", "break;"],
  );
}

#[test]
fn parameters_and_loop_elements_are_not_dropped() {
  let source = format!(
    "{}
fn consume(Res r) {{
  printf(\"%d\\n\", r.id);
}}

fn main {{
  items := int[2]{{1, 2}};
  for (item : items) {{
    local := Res{{ id: item }};
    printf(\"%d\\n\", local.id);
  }}
}}
",
    RESOURCE
  );
  let c = generated_c(&source);

  assert!(!c.contains("Res_drop(&r);"), "parameter must not be dropped");
  assert!(
    !c.contains("Res_drop(&item);"),
    "loop element copy must not be dropped"
  );
  assert!(
    c.contains("Res_drop(&local);"),
    "a struct declared in the loop body must be dropped"
  );
}
