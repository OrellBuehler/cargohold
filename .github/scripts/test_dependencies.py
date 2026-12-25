#!/usr/bin/env -S python3 -B
import unittest

from dependencies import has_unsafe, read_list, read_tree


class HasUnsafe(unittest.TestCase):
    def test_code(self):
        self.assertTrue(has_unsafe("fn a() { unsafe { b() } }"))
        self.assertTrue(has_unsafe("unsafe impl Send for A {}"))
        self.assertTrue(has_unsafe("fn a<'a>(b: &'a str) { let c = '\"'; unsafe { d() } let e = '\"'; }"))
        self.assertTrue(has_unsafe('let a = r#"x"y"#; unsafe { b() }'))
        self.assertTrue(has_unsafe("let a = '\\''; unsafe { b() }"))

    def test_text(self):
        self.assertFalse(has_unsafe("#![forbid(unsafe_code)]"))
        self.assertFalse(has_unsafe("// unsafe\n/* unsafe\nunsafe */ fn a() {}"))
        self.assertFalse(has_unsafe('let a = "unsafe \\" unsafe";'))
        self.assertFalse(has_unsafe('let a = r#"unsafe " unsafe"#;'))

    def test_list(self):
        self.assertEqual(read_list("a runs the thing\n\nb\n"), {"a": "runs the thing", "b": ""})

    def test_tree(self):
        text = "slab v0.4.12\nserde_derive v1.0.1 (proc-macro)\napp v0.0.0 (/src/app)\nslab v0.4.12 (*)\n"
        self.assertEqual(
            read_tree(text), {("slab", "v0.4.12"), ("serde_derive", "v1.0.1"), ("app", "v0.0.0")}
        )


if __name__ == "__main__":
    unittest.main()
